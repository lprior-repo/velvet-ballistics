#![forbid(unsafe_code)]

mod action_failure_route;
pub(crate) mod choose;
pub(crate) mod error_routing;
pub(crate) mod expr_eval;
mod expression_failure;
pub(crate) mod node_helpers;
pub(crate) mod object_list;
pub mod repeat;
pub(crate) mod run_loop;
pub(crate) mod signals;
pub(crate) mod step;
pub mod suspension;
pub(crate) mod validate;

pub use crate::errors::EngineError;
pub use crate::frame::RunFrame;
pub use crate::value_store::ValueStore;
pub use crate::workflow::CompiledWorkflow;
pub use action_failure_route::find_error_handler_for_failure;
pub use error_routing::{
    ErrorHandlerOutcome, ErrorSlotData, abandon_together_scopes, abandoned_together_count,
    route_error_handler, routes_step_failure,
};
pub use expr_eval::eval_accessor;
pub use expr_eval::eval_accessor_with_store;
pub use expr_eval::eval_expr;
pub use expr_eval::eval_expr_with_store;
pub use expression_failure::is_ordinary_expression_failure;
pub use object_list::build_list;
pub use object_list::build_list as build_list_impl;
pub use object_list::build_object;
pub use object_list::build_object as build_object_impl;
pub use run_loop::{drive_deterministic, run_until_blocked};
pub use signals::{ChainStep, chain_step};
pub use signals::{EngineSignal, LaneRearm, StepBudget, lane_rearm};
pub use step::{
    journal_action_suspended, record_requested_mark, resume_action_completion,
    resume_action_failure, step_once,
};
pub use validate::{
    validate_compiled_workflow, validate_no_nested_together, validate_node_bounds,
    validate_resource_contract, validate_transition_target,
};

use crate::ids::RunId;

pub fn new_run_frame(run_id: RunId, workflow: &CompiledWorkflow) -> Result<RunFrame, EngineError> {
    RunFrame::new(
        run_id,
        workflow.entry(),
        workflow.node_count(),
        workflow.slot_count(),
    )
}

#[cfg(test)]
mod tests;
