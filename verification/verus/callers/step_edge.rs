const CALLS: [&str; 1] = ["step_edge_allowed"];

#[path = "crates/vb_core/src/workflow/plan_successors.rs"]
mod plan_successors {
pub fn plan_step_transition_allowed(
    workflow: &CompiledWorkflow,
    previous: StepIdx,
    next: StepIdx,
) -> bool {
    let successor_found = control_successors(workflow, previous).contains(&next);
    step_edge_allowed(previous.get(), next.get(), successor_found)
}

}
