#![forbid(unsafe_code)]

#[path = "../../crates/vb_core/src/engine/signals/budget.rs"]
mod budget;
#[path = "../../crates/vb_core/src/budget/dimension.rs"]
mod dimension;
#[path = "../../crates/vb_core/src/frame/rearm_bounds.rs"]
mod rearm_bounds;
#[path = "../../crates/vb_core/src/action/retry.rs"]
mod retry;
#[path = "../../crates/vb_runtime/src/shard/timer_authority.rs"]
mod timer_authority;

#[path = "../../crates/vb_core/src/frame/parallel_capacity.rs"]
mod parallel_capacity;
