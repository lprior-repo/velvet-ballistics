#![forbid(unsafe_code)]

use vb_core::engine::{EngineError, LaneRearm, StepBudget, lane_rearm};
use vb_core::frame::{RunFrame, StepState};
use vb_core::ids::StepIdx;
use vb_core::workflow::{CompiledNode, CompiledNodeKind, CompiledWorkflow};

use crate::engine::drive::recovery::DriveState;
use crate::engine::drive::timers::try_consume_step_budget;
use crate::engine::helpers::mark_step_after_signal;
use crate::engine::types::{
    EvidenceCollector, RuntimeEngineError, RuntimeEngineResult, RuntimeSignal,
};
use crate::primitives::collect::CollectStates;
use crate::recovery::handler_route_for_failure;

pub(crate) struct DriveStep<'a> {
    pub pc: StepIdx,
    pub node: &'a CompiledNode,
}

pub(crate) fn begin_drive_step<'a>(
    plan: &'a CompiledWorkflow,
    run: &mut RunFrame,
    budget: &mut StepBudget,
    evidence: &mut EvidenceCollector,
) -> RuntimeEngineResult<Option<DriveStep<'a>>> {
    if !try_consume_step_budget(budget)? {
        return Ok(None);
    }
    let pc = run.pc();
    let node = plan
        .node(pc)
        .ok_or(EngineError::InvalidProgramCounter { step: pc })?;
    let resumed = resumes_journaled_handler(plan, node, run)?;
    super::loop_rearm::validate_activation(plan, node, run, resumed)?;
    rearm_foreach_entry_before_resume(plan, run, pc)?;
    if !resumed {
        evidence
            .push_step_started(pc)
            .map_err(RuntimeEngineError::Core)?;
        run.mark_running(pc).map_err(RuntimeEngineError::Core)?;
    }
    Ok(Some(DriveStep { pc, node }))
}

fn rearm_foreach_entry_before_resume(
    plan: &CompiledWorkflow,
    run: &mut RunFrame,
    step: StepIdx,
) -> RuntimeEngineResult<()> {
    if run.step_state(step).map_err(RuntimeEngineError::Core)? != StepState::Succeeded {
        return Ok(());
    }
    if concurrent_foreach_body_owner(plan, step).is_some() {
        run.mark_pending(step).map_err(RuntimeEngineError::Core)?;
    }
    Ok(())
}

pub(crate) fn concurrent_foreach_body_owner(
    plan: &CompiledWorkflow,
    step: StepIdx,
) -> Option<StepIdx> {
    for raw in 0..plan.node_count() {
        let owner = StepIdx::new(raw);
        let Some(node) = plan.node(owner) else {
            continue;
        };
        let CompiledNodeKind::ForEachConcurrentStart { body, join, .. } = &node.kind else {
            continue;
        };
        if *body != step || owner >= step || step >= *join {
            continue;
        }
        return matches!(
            plan.node(*join).map(|node| &node.kind),
            Some(CompiledNodeKind::ConcurrentGroupJoin { owner: join_owner }) if *join_owner == owner
        )
        .then_some(owner);
    }
    None
}

fn resumes_journaled_handler(
    plan: &CompiledWorkflow,
    node: &CompiledNode,
    run: &RunFrame,
) -> RuntimeEngineResult<bool> {
    if run.step_state(node.id).map_err(RuntimeEngineError::Core)? != StepState::Running {
        return Ok(false);
    }
    for raw in 0..plan.node_count() {
        let Some(candidate) = plan.node(StepIdx::new(raw)) else {
            continue;
        };
        if run
            .step_state(candidate.id)
            .map_err(RuntimeEngineError::Core)?
            != StepState::Failed
        {
            continue;
        }
        let Some(route) = handler_route_for_failure(plan, candidate.id) else {
            continue;
        };
        if route.handler == node.id || route.handler_body == Some(node.id) {
            return Ok(true);
        }
    }
    Ok(false)
}

pub(super) fn loop_body_target(node: &CompiledNode) -> Option<StepIdx> {
    match node.kind {
        CompiledNodeKind::ForEachNext { body, .. }
        | CompiledNodeKind::ReduceNext { body, .. }
        | CompiledNodeKind::CollectNext { body, .. } => Some(body),
        CompiledNodeKind::RepeatCheck { .. } => node.routing.next.step(),
        _ => None,
    }
}

pub(super) fn owned_continuation_rearm(
    plan: &CompiledWorkflow,
    run: &mut RunFrame,
    step: &DriveStep<'_>,
) -> RuntimeEngineResult<()> {
    let Some(body) = loop_body_target(step.node) else {
        return Ok(());
    };
    if run.pc() != body {
        return Ok(());
    }
    if body >= step.pc {
        return Ok(());
    }
    super::loop_rearm::loop_body_rearm(plan, run, step.pc, body)
}

fn concurrent_lane_rearm(
    plan: &CompiledWorkflow,
    run: &mut RunFrame,
    step: &DriveStep<'_>,
) -> RuntimeEngineResult<()> {
    let CompiledNodeKind::ConcurrentLaneEnd { owner, .. } = step.node.kind else {
        return Ok(());
    };
    let Some(body) = concurrent_foreach_body(plan, owner)? else {
        return Ok(());
    };
    if run.pc() != body || body > step.pc {
        return Ok(());
    }
    let rearm = lane_rearm_plan(plan, run, body, step.pc)?;
    apply_lane_rearm(plan, run, body, step.pc, &rearm)
}

// Every decision is made against the states as they were on entry: a handler can sit
// before its failed step, so no step is re-armed until the whole plan is known.
fn lane_rearm_plan(
    plan: &CompiledWorkflow,
    run: &RunFrame,
    body: StepIdx,
    lane_end: StepIdx,
) -> RuntimeEngineResult<Vec<(StepIdx, StepState)>> {
    let mut rearm = Vec::new();
    for raw in body.get()..=lane_end.get() {
        let lane_step = StepIdx::new(raw);
        if lane_decision(plan, run, lane_step, body, lane_end)? == LaneRearm::Pending {
            let state = run
                .step_state(lane_step)
                .map_err(RuntimeEngineError::Core)?;
            rearm.push((lane_step, state));
        }
    }
    Ok(rearm)
}

fn apply_lane_rearm(
    plan: &CompiledWorkflow,
    run: &mut RunFrame,
    body: StepIdx,
    lane_end: StepIdx,
    rearm: &[(StepIdx, StepState)],
) -> RuntimeEngineResult<()> {
    for &(lane_step, state) in rearm {
        if state == StepState::Failed {
            run.rearm_handled_lane_failure(plan, body, lane_end, lane_step)
                .map_err(RuntimeEngineError::Core)?;
        } else {
            run.mark_pending(lane_step)
                .map_err(RuntimeEngineError::Core)?;
        }
    }
    Ok(())
}

fn lane_decision(
    plan: &CompiledWorkflow,
    run: &RunFrame,
    lane_step: StepIdx,
    body: StepIdx,
    lane_end: StepIdx,
) -> RuntimeEngineResult<LaneRearm> {
    let state = run
        .step_state(lane_step)
        .map_err(RuntimeEngineError::Core)?;
    if lane_step == body && state == StepState::Succeeded {
        return Ok(LaneRearm::Keep);
    }
    let handled = handled_inside_lane(plan, run, lane_step, body, lane_end)?;
    match lane_rearm(state, handled) {
        LaneRearm::Refuse => Err(RuntimeEngineError::Core(
            EngineError::InternalInvariantViolation {
                reason: "unhandled failure inside a concurrent lane".into(),
            },
        )),
        decision => Ok(decision),
    }
}

fn handled_inside_lane(
    plan: &CompiledWorkflow,
    run: &RunFrame,
    failed: StepIdx,
    body: StepIdx,
    lane_end: StepIdx,
) -> RuntimeEngineResult<bool> {
    if run.step_state(failed).map_err(RuntimeEngineError::Core)? != StepState::Failed {
        return Ok(false);
    }
    let node = plan
        .node(failed)
        .ok_or(EngineError::InvalidProgramCounter { step: failed })?;
    let Some(handler) = node.routing.error.handler() else {
        return Ok(false);
    };
    if handler < body || handler > lane_end {
        return Ok(false);
    }
    Ok(run.step_state(handler).map_err(RuntimeEngineError::Core)? == StepState::Succeeded)
}

fn concurrent_foreach_body(
    plan: &CompiledWorkflow,
    owner: StepIdx,
) -> RuntimeEngineResult<Option<StepIdx>> {
    let start = plan
        .node(owner)
        .ok_or(EngineError::InvalidProgramCounter { step: owner })?;
    Ok(match start.kind {
        CompiledNodeKind::ForEachConcurrentStart { body, .. } => Some(body),
        _ => None,
    })
}

pub(crate) fn finish_drive_step(
    plan: &CompiledWorkflow,
    run: &mut RunFrame,
    evidence: &mut EvidenceCollector,
    collect_states: &CollectStates,
    step: DriveStep<'_>,
    signal: &RuntimeSignal,
    drive_state: &mut DriveState,
) -> RuntimeEngineResult<()> {
    if run.step_state(step.pc).map_err(RuntimeEngineError::Core)? == vb_core::StepState::Failed {
        super::actions::emit_error_slot_evidence(plan, run, evidence, step.node)?;
        evidence
            .push_step_failed(step.pc)
            .map_err(RuntimeEngineError::Core)?;
        return Ok(());
    }
    super::actions::emit_slot_evidence(run, evidence, collect_states, step.node, drive_state)?;
    if signal_is_success(signal) {
        mark_step_after_signal(run, step.pc, signal)?;
        evidence
            .push_step_succeeded(step.pc, step.node.output.slot())
            .map_err(RuntimeEngineError::Core)?;
        rearm_after_success(plan, run, &step)?;
    } else {
        mark_step_after_signal(run, step.pc, signal)?;
    }
    Ok(())
}

fn rearm_after_success(
    plan: &CompiledWorkflow,
    run: &mut RunFrame,
    step: &DriveStep<'_>,
) -> RuntimeEngineResult<()> {
    owned_continuation_rearm(plan, run, step)?;
    concurrent_lane_rearm(plan, run, step)
}

pub(super) const fn signal_is_success(signal: &RuntimeSignal) -> bool {
    matches!(signal, RuntimeSignal::Continue | RuntimeSignal::Finished(_))
}
