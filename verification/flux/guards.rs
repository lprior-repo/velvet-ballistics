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

#[path = "../../crates/vb_runtime/src/quota/account.rs"]
mod account;
#[path = "../../crates/vb_core/src/value_store/arena_cap.rs"]
mod arena_cap;
#[path = "../../crates/vb_runtime/src/admission/decision.rs"]
mod decision;
#[path = "../../crates/vb_runtime/src/shard/fencing_kernel.rs"]
mod fencing_kernel;
#[path = "../../crates/vb_core/src/budget/lifetime_kernel.rs"]
mod lifetime_kernel;
#[path = "../../crates/vb_runtime/src/shard/run_limits.rs"]
mod run_limits;
#[path = "../../crates/vb_core/src/workflow/step_edge.rs"]
mod step_edge;
#[path = "../../crates/vb_runtime/src/shard/ticket_kernel.rs"]
mod ticket_kernel;

#[path = "../../crates/vb_storage/src/journal/append_baseline.rs"]
mod append_baseline;
#[path = "../../crates/vb_core/src/manual_gate/authorization.rs"]
mod authorization;
#[path = "../../crates/vb_ipc/src/server/connection_policy.rs"]
mod connection_policy;
#[path = "../../crates/vb_runtime/src/primitives/collect/page_kernel.rs"]
mod page_kernel;
#[path = "../../crates/vb_runtime/src/shard/run_table.rs"]
mod run_table;
#[path = "../../crates/vb_runtime/src/primitives/collect/page_identity.rs"]
mod page_identity;
#[path = "../../crates/vb_runtime/src/primitives/iteration_bounds.rs"]
mod iteration_bounds;
#[path = "../../crates/vb_runtime/src/engine/execute/lane_limits.rs"]
mod lane_limits;
#[path = "../../crates/vb_runtime/src/engine/drive/loop_guards.rs"]
mod loop_guards;
#[path = "../../crates/vb_core/src/action/action_bounds.rs"]
mod action_bounds;
#[path = "../../crates/vb_runtime/src/action/dispatch_guard.rs"]
mod dispatch_guard;
#[path = "../../crates/vb_core/src/value_store/value_bounds.rs"]
mod value_bounds;

#[path = "../../crates/vb_runtime/src/shard/types/migration/move_kernel.rs"]
mod move_kernel;
#[path = "../../crates/vb_runtime/src/shard/helpers/capacity.rs"]
mod places;
#[path = "../../crates/vb_core/src/action/ticket_match.rs"]
mod ticket_match;
#[path = "../../crates/vb_core/src/action/name_rules.rs"]
mod name_rules;
#[path = "../../crates/vb_runtime/src/primitives/branch_bounds.rs"]
mod branch_bounds;
#[path = "../../crates/vb_core/src/engine/expr_eval/operand_bounds.rs"]
mod operand_bounds;
#[path = "../../crates/vb_core/src/engine/operand_policy.rs"]
mod operand_policy;
#[path = "../../crates/vb_runtime/src/engine/lane_owner.rs"]
mod lane_owner;
#[path = "../../crates/vb_runtime/src/engine/step_route.rs"]
mod step_route;
#[path = "../../crates/vb_core/src/engine/validate/nested_bounds.rs"]
mod nested_bounds;
