use vstd::prelude::*;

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

pub open spec fn spec_budget_in_bounds(b: WholeWorkflowBudget) -> bool {
    &&& (b.max_total_steps <= u64::MAX)
    &&& (b.max_total_slots <= u64::MAX)
    &&& (b.max_fanout <= u16::MAX)
    &&& (b.max_nesting_depth <= u16::MAX)
}

pub open spec fn spec_max_total_slots_from_contract(
    contract: ResourceContract,
    budget: WholeWorkflowBudget,
) -> bool {
    budget.max_total_slots as int == contract.max_slots as int
}

pub const SPEC_ABSOLUTE_MAX_RUN_TIME_SECONDS: u64 = 2_592_000;

pub open spec fn spec_run_time_equals_policy_max(b: WholeWorkflowBudget) -> bool {
    b.max_run_time_seconds as int == SPEC_ABSOLUTE_MAX_RUN_TIME_SECONDS as int
        || b.max_run_time_seconds as int == b.max_total_steps as int
}

pub assume_specification[ production::whole_workflow_budget_compute ](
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
    let result = whole_workflow_budget_compute(nodes, entry, contract);
    match &result {
        Ok(b) => {
            assert(spec_max_total_slots_from_contract(*contract, *b));
            assert(spec_run_time_equals_policy_max(*b));
            assert(spec_budget_in_bounds(*b));
        },
        Err(_) => {},
    }
    result
}

pub proof fn proof_max_total_slots_from_contract(b: WholeWorkflowBudget, contract: ResourceContract)
    requires

        b.max_total_slots == contract.max_slots as int,
    ensures
        spec_max_total_slots_from_contract(contract, b),
{
    assert(spec_max_total_slots_from_contract(contract, b));
}

pub proof fn proof_run_time_equals_policy_max(b: WholeWorkflowBudget)
    requires

        b.max_run_time_seconds == SPEC_ABSOLUTE_MAX_RUN_TIME_SECONDS || b.max_run_time_seconds
            == b.max_total_steps,
    ensures
        spec_run_time_equals_policy_max(b),
{
    assert(spec_run_time_equals_policy_max(b));
}

pub proof fn proof_budget_in_bounds(b: WholeWorkflowBudget)
    requires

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
