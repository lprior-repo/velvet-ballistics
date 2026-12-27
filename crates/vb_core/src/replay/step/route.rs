use crate::engine::suspension::validate_suspension_inputs;
use crate::errors::EngineError;
use crate::frame::RunFrame;
use crate::value_store::ValueStore;
use crate::workflow::{CompiledNode, CompiledWorkflow};

use super::super::{ReplayError, engine_to_replay_err};
use super::concurrent_trace::replay_concurrent_trace_step;
use super::dispatch::replay_node;
use super::types::{ReplayAction, ReplayCollectStates};

/// Replays one node and follows its failure to its handler, as the engine does.
///
/// # Errors
/// Returns the failure of a node that names no handler.
pub fn replay_step_with_collect(
    node: &CompiledNode,
    run: &mut RunFrame,
    store: &mut ValueStore,
    plan: &CompiledWorkflow,
    collect_states: &mut ReplayCollectStates,
) -> Result<ReplayAction, ReplayError> {
    let replayed = match validate_suspension_inputs(run, &node.kind) {
        Err(error) if node.routing.error.handler().is_some() => Err(engine_to_replay_err(error)),
        // A frame derived without the inputs of its run still stops at the suspension.
        _ => replay_node(node, run, store, plan, collect_states),
    };
    route_failure(plan, run, node, replayed)
}

/// Replays one journaled step. It differs from [`replay_step_with_collect`] in a concurrent
/// for_each, which the journal records step by step and not as one node, and it refuses a
/// suspension whose operands the engine would have refused.
///
/// # Errors
/// Returns the failure of a node that names no handler.
pub fn replay_trace_step(
    node: &CompiledNode,
    run: &mut RunFrame,
    store: &mut ValueStore,
    plan: &CompiledWorkflow,
    collect_states: &mut ReplayCollectStates,
) -> Result<ReplayAction, ReplayError> {
    let replayed = match replay_concurrent_trace_step(plan, run, store, node).transpose() {
        Some(replayed) => replayed,
        None => validate_suspension_inputs(run, &node.kind)
            .map_err(engine_to_replay_err)
            .and_then(|()| replay_node(node, run, store, plan, collect_states)),
    };
    route_failure(plan, run, node, replayed)
}

/// The only place where replay leaves a failed node.
fn route_failure(
    plan: &CompiledWorkflow,
    run: &mut RunFrame,
    node: &CompiledNode,
    replayed: Result<ReplayAction, ReplayError>,
) -> Result<ReplayAction, ReplayError> {
    let failure = match replayed {
        Err(failure)
            if node.routing.error.handler().is_some()
                && crate::engine::routes_step_failure(&node.kind) =>
        {
            failure
        }
        other => return other,
    };
    run.mark_failed(node.id).map_err(engine_to_replay_err)?;
    crate::engine::route_error_handler(plan, run, node.id, &engine_failure(failure))
        .map_err(engine_to_replay_err)?;
    Ok(ReplayAction::Continue(run.pc()))
}

fn engine_failure(failure: ReplayError) -> EngineError {
    match failure {
        ReplayError::Engine(error) => error,
        ReplayError::StepNotFound { step } => EngineError::InvalidProgramCounter { step },
        ReplayError::SlotNotAvailable { slot } => EngineError::SlotUninitialized { slot },
        ReplayError::IterationLimitExceeded { resource } => {
            EngineError::IterationLimitExceeded { resource }
        }
        ReplayError::Internal { reason } => EngineError::InvalidCompiledWorkflow { reason },
        ReplayError::ExpressionEvalFailed { .. } | ReplayError::NonDeterministicStep { .. } => {
            EngineError::InvalidCompiledWorkflow {
                reason: "step failed during replay",
            }
        }
    }
}
