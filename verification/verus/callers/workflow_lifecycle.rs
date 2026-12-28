const CALLS: [&str; 1] = ["lifecycle_policy::permits"];

#[path = "crates/vb_core/src/workflow/lifecycle.rs"]
mod lifecycle {
pub const fn check_lifecycle_transition(state: LifecycleState, cmd: LifecycleCommand) -> bool {
    super::lifecycle_policy::permits(state, cmd)
}
}
