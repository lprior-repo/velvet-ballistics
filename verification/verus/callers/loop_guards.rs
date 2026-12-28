const CALLS: [&str; 6] = ["loop_guards::ordered", "loop_guards::backedge", "loop_guards::contains", "loop_guards::completed", "loop_guards::may_enter", "loop_guards::consistent"];

#[path = "crates/vb_runtime/src/engine/drive/loop_rearm.rs"]
mod loop_rearm {
fn check_region(
    plan: &CompiledWorkflow,
    control: StepIdx,
    body: StepIdx,
) -> RuntimeEngineResult<()> {
    let region = plan
        .loop_region(control)
        .ok_or_else(|| invalid("loop_region cache miss for control step"))?;

    if region.body() != body || region.control() != control {
        return Err(invalid("loop_region cache body/control mismatch"));
    }

    let start = region.start();
    let done = region.done();

    if !super::loop_guards::ordered(start.get(), body.get(), control.get(), done.get()) {
        return Err(invalid("loop_region index ordering violated"));
    }

    Ok(())
}

fn preflight(
    plan: &CompiledWorkflow,
    run: &RunFrame,
    body: StepIdx,
    control: StepIdx,
) -> RuntimeEngineResult<()> {
    for raw in body.get()..=control.get() {
        let step = StepIdx::new(raw);
        let _node = plan.node(step).ok_or(RuntimeEngineError::Core(
            EngineError::InvalidProgramCounter { step },
        ))?;

        if plan.nested_activation_blocked(step).is_none() {
            return Err(invalid("loop activation metadata missing"));
        }

        let state = run.step_state(step).map_err(RuntimeEngineError::Core)?;

        match state {
            StepState::Pending => {}
            StepState::Succeeded => {}
            StepState::Failed
                if run
                    .validate_handled_failure_rearm(plan, control, step)
                    .is_ok() => {}
            _ => {
                return Err(invalid("loop body step not in rearmable state"));
            }
        }
    }
    validate_nested_completion(plan, run, body, control)
}

fn reset_completed(
    plan: &CompiledWorkflow,
    run: &mut RunFrame,
    body: StepIdx,
    control: StepIdx,
) -> RuntimeEngineResult<()> {
    for raw in body.get()..control.get() {
        let step = StepIdx::new(raw);
        if run.step_state(step).map_err(RuntimeEngineError::Core)? == StepState::Failed {
            run.rearm_handled_failure(plan, control, step)
                .map_err(RuntimeEngineError::Core)?;
        }
    }
    for raw in body.get()..=control.get() {
        let step = StepIdx::new(raw);
        let state = run.step_state(step).map_err(RuntimeEngineError::Core)?;
        if state == StepState::Succeeded {
            run.mark_pending(step).map_err(RuntimeEngineError::Core)?;
        }
    }
    Ok(())
}

pub(super) fn loop_body_rearm(
    plan: &CompiledWorkflow,
    run: &mut RunFrame,
    control: StepIdx,
    body: StepIdx,
) -> RuntimeEngineResult<()> {
    check_region(plan, control, body)?;

    if run.pc() != body
        || run.step_state(control).map_err(RuntimeEngineError::Core)? != StepState::Succeeded
    {
        return Err(invalid("loop rearm requires successful owned backedge"));
    }

    preflight(plan, run, body, control)?;
    reset_completed(plan, run, body, control)
}

pub(super) fn validate_activation(
    plan: &CompiledWorkflow,
    node: &CompiledNode,
    run: &RunFrame,
    allow_running: bool,
) -> RuntimeEngineResult<()> {
    validate_running_state(run, node, allow_running)?;
    validate_containing_loop_starts(plan, node.id, run)?;
    match plan.nested_activation_blocked(node.id) {
        Some(true) | Some(false) => {}
        None if requires_activation_metadata(&node.kind) => {
            return Err(invalid("loop activation metadata missing"));
        }
        None => {}
    }
    if let Some(body) = super::transitions::loop_body_target(node)
        && body < node.id
    {
        check_region(plan, node.id, body)?;
    }
    Ok(())
}

fn validate_running_state(
    run: &RunFrame,
    node: &CompiledNode,
    allow_running: bool,
) -> RuntimeEngineResult<()> {
    let state = run.step_state(node.id).map_err(RuntimeEngineError::Core)?;
    if !super::loop_guards::may_enter(state == StepState::Running, allow_running) {
        return Err(invalid("node already running"));
    }
    Ok(())
}

fn validate_containing_loop_starts(
    plan: &CompiledWorkflow,
    node_id: StepIdx,
    run: &RunFrame,
) -> RuntimeEngineResult<()> {
    for raw in 0..plan.node_count() {
        let control = StepIdx::new(raw);
        if let Some(region) = plan.loop_region(control)
            && super::loop_guards::contains(
                region.body().get(),
                node_id.get(),
                region.control().get(),
            )
        {
            let start_state = run
                .step_state(region.start())
                .map_err(RuntimeEngineError::Core)?;
            if start_state != StepState::Succeeded {
                return Err(invalid("containing loop region start not succeeded"));
            }
        }
    }
    Ok(())
}

fn requires_activation_metadata(kind: &CompiledNodeKind) -> bool {
    matches!(
        kind,
        CompiledNodeKind::ForEachStart { .. }
            | CompiledNodeKind::ForEachNext { .. }
            | CompiledNodeKind::CollectStart { .. }
            | CompiledNodeKind::CollectNext { .. }
            | CompiledNodeKind::ReduceStart { .. }
            | CompiledNodeKind::ReduceNext { .. }
            | CompiledNodeKind::RepeatStart { .. }
            | CompiledNodeKind::RepeatCheck { .. }
            | CompiledNodeKind::TogetherStart { .. }
    )
}

}

#[path = "crates/vb_runtime/src/engine/drive/loop_rearm/nested.rs"]
mod nested {
fn validate_nested_region(
    plan: &CompiledWorkflow,
    run: &RunFrame,
    control: StepIdx,
    region: &CompiledLoopRegion,
) -> RuntimeEngineResult<()> {
    let start = run
        .step_state(region.start())
        .map_err(crate::engine::types::RuntimeEngineError::Core)?;
    if matches!(start, StepState::Succeeded | StepState::Failed)
        && recovered_exit(plan, run, control, region.start(), region.control())?
    {
        return Ok(());
    }
    let latch = run
        .step_state(region.control())
        .map_err(crate::engine::types::RuntimeEngineError::Core)?;
    let untouched = nested_region_untouched(run, region.body(), region.control())?;
    let valid = match start {
        StepState::Pending => untouched,
        StepState::Succeeded => nested_region_completed(plan, run, region, latch, untouched)?,
        _ => false,
    };
    if !valid {
        return Err(invalid("nested loop region not consistently completed"));
    }
    Ok(())
}

fn nested_region_completed(
    plan: &CompiledWorkflow,
    run: &RunFrame,
    region: &CompiledLoopRegion,
    latch: StepState,
    untouched: bool,
) -> RuntimeEngineResult<bool> {
    let done = run
        .step_state(region.done())
        .map_err(crate::engine::types::RuntimeEngineError::Core)?;
    let may_skip = plan.node(region.start()).is_some_and(|node| {
        matches!(
            node.kind,
            CompiledNodeKind::ForEachStart { .. }
                | CompiledNodeKind::CollectStart { .. }
                | CompiledNodeKind::ReduceStart { .. }
        )
    });
    Ok(super::super::loop_guards::completed(
        done == StepState::Succeeded,
        latch == StepState::Succeeded,
        may_skip,
        untouched,
    ))
}

fn validate_together_completion(
    plan: &CompiledWorkflow,
    run: &RunFrame,
    control: StepIdx,
    start: StepIdx,
    join: StepIdx,
    branches: &[StepIdx],
) -> RuntimeEngineResult<()> {
    let state = run
        .step_state(start)
        .map_err(crate::engine::types::RuntimeEngineError::Core)?;
    if matches!(state, StepState::Succeeded | StepState::Failed)
        && recovered_exit(plan, run, control, start, join)?
    {
        return Ok(());
    }
    let expected = if state == StepState::Succeeded {
        StepState::Succeeded
    } else {
        StepState::Pending
    };
    validate_together_join(run, join, expected)?;
    validate_together_branches(run, branches, expected)
}

fn validate_together_join(
    run: &RunFrame,
    join: StepIdx,
    expected: StepState,
) -> RuntimeEngineResult<()> {
    let actual = run
        .step_state(join)
        .map_err(crate::engine::types::RuntimeEngineError::Core)?;
    if !super::super::loop_guards::consistent(
        expected == StepState::Succeeded,
        actual == StepState::Succeeded,
        actual == StepState::Pending,
    ) {
        return Err(invalid("nested together join not consistently completed"));
    }
    Ok(())
}

fn validate_together_branches(
    run: &RunFrame,
    branches: &[StepIdx],
    expected: StepState,
) -> RuntimeEngineResult<()> {
    for branch in branches {
        let actual = run
            .step_state(*branch)
            .map_err(crate::engine::types::RuntimeEngineError::Core)?;
        if !super::super::loop_guards::consistent(
            expected == StepState::Succeeded,
            actual == StepState::Succeeded,
            actual == StepState::Pending,
        ) {
            return Err(invalid("nested together branch not consistently completed"));
        }
    }
    Ok(())
}

}

#[path = "crates/vb_runtime/src/engine/drive/transitions.rs"]
mod transitions {
pub(super) fn owned_continuation_rearm(
    plan: &CompiledWorkflow,
    run: &mut RunFrame,
    step: &DriveStep<'_>,
) -> RuntimeEngineResult<()> {
    let Some(body) = loop_body_target(step.node) else {
        return Ok(());
    };
    if !super::loop_guards::backedge(run.pc().get(), body.get(), step.pc.get()) {
        return Ok(());
    }
    super::loop_rearm::loop_body_rearm(plan, run, step.pc, body)
}

}
