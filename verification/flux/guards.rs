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

#[path = "../../crates/vb_http/src/limit_policy.rs"]
mod limit_policy;

#[path = "../../crates/vb_ipc/src/frame_size.rs"]
mod frame_size;

#[path = "../../crates/vb_ipc/src/server/answer_ticket.rs"]
mod answer_ticket;

#[path = "../../crates/vb_ipc/src/server/poll_policy.rs"]
mod poll_policy;
#[path = "../../crates/vb_storage/src/inputs/submission/submission_origin.rs"]
mod submission_origin;

#[path = "../../crates/vb_storage/src/queue/writer/group/batch_shape.rs"]
mod batch_shape;

#[path = "../../crates/vb_storage/src/keys/trim_scope.rs"]
mod trim_scope;

#[path = "../../crates/vb_storage/src/digest_binding.rs"]
mod digest_binding;

#[path = "../../crates/vb_storage/src/keys/key_guard.rs"]
mod key_guard;

#[path = "../../crates/vb_storage/src/journal/replay/push_limit.rs"]
mod push_limit;

#[path = "../../crates/vb_storage/src/status_byte.rs"]
mod status_byte;

#[path = "../../crates/vb_storage/src/payload_bound.rs"]
mod payload_bound;

#[path = "../../crates/vb_storage/src/receipt_guard.rs"]
mod receipt_guard;

#[path = "../../crates/vb_storage/src/stage_limit.rs"]
mod stage_limit;

#[path = "../../crates/vb_storage/src/ticket_guard.rs"]
mod ticket_guard;

#[path = "../../crates/vb_storage/src/register_policy.rs"]
mod register_policy;

#[path = "../../crates/vb_storage/src/pack_list.rs"]
mod pack_list;

#[path = "../../crates/vb_storage/src/submission_policy.rs"]
mod submission_policy;
#[path = "../../crates/vb_runtime/src/shard/types/migration/move_kernel.rs"]
mod move_kernel;
#[path = "../../crates/vb_runtime/src/shard/helpers/capacity.rs"]
mod places;

#[path = "../../crates/vb_core/src/workflow/forward_edges/progress.rs"]
mod progress;
#[path = "../../crates/vb_core/src/workflow/loop_regions/interval.rs"]
mod interval;
#[path = "../../crates/vb_core/src/workflow/compile_limits.rs"]
mod compile_limits;
#[path = "../../crates/vb_core/src/root_bundle/bundle_limits.rs"]
mod bundle_limits;
#[path = "../../crates/vb_core/src/workflow/lane_order.rs"]
mod lane_order;
#[path = "../../crates/vb_core/src/workflow/input_bounds.rs"]
mod input_bounds;
#[path = "../../crates/vb_core/src/workflow/peak_policy.rs"]
mod peak_policy;
#[path = "../../crates/vb_core/src/workflow/loop_policy.rs"]
mod loop_policy;
#[path = "../../crates/vb_core/src/workflow/source_policy.rs"]
mod source_policy;
#[path = "../../crates/vb_core/src/workflow/target_policy.rs"]
mod target_policy;
#[path = "../../crates/vb_core/src/workflow/scope_policy.rs"]
mod scope_policy;
#[path = "../../crates/vb_core/src/workflow/stack_policy.rs"]
mod stack_policy;

#[path = "../../crates/vb_core/src/budget/budget_bounds.rs"]
mod budget_bounds;

#[path = "../../crates/vb_core/src/budget/graph_domain.rs"]
mod graph_domain;

#[path = "../../crates/vb_core/src/budget/concurrent/lane_bounds.rs"]
mod lane_bounds;

#[path = "../../crates/vb_core/src/budget/concurrent/loop_width.rs"]
mod loop_width;

#[path = "../../crates/vb_core/src/manual_gate/gate_identity.rs"]
mod gate_identity;

#[path = "../../crates/vb_core/src/budget/concurrent/choice_peak.rs"]
mod choice_peak;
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

#[path = "../../crates/vb_runtime/src/run_checkpoint/image_identity.rs"]
mod image_identity;
#[path = "../../crates/vb_runtime/src/run_checkpoint/retry_guard.rs"]
mod retry_guard;
