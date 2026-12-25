const CALLS: [&str; 1] = ["lane_rearm"];

#[path = "crates/vb_runtime/src/engine/drive/transitions.rs"]
mod transitions {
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

}
