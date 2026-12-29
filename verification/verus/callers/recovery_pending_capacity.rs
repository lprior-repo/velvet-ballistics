const CALLS: [&str; 2] = ["recovery_pending_capacity::permits", "attempts::validate_pending_action_capacity"];

#[path = "crates/vb_runtime/src/runtime/recovery_product/attempts.rs"]
mod attempts {
pub(super) fn validate_pending_action_capacity(
    boundary: RecoveredRunBoundary,
    workflow: &CompiledWorkflow,
    frame: Option<&RunFrame>,
) -> RuntimeResult<()> {
    let Some(pending) = boundary.pending_action_ticket() else {
        return Ok(());
    };
    let ticket = pending.ticket();
    let source = capacity_source(ticket.step, workflow, frame)?;
    if !recovery_pending_capacity::permits(ticket.capacity, source) {
        return Err(action_capacity_mismatch());
    }
    Ok(())
}

fn capacity_source(
    step: StepIdx,
    workflow: &CompiledWorkflow,
    frame: Option<&RunFrame>,
) -> RuntimeResult<recovery_pending_capacity::Source> {
    use recovery_pending_capacity::Source;
    let node = workflow.node(step).ok_or_else(action_capacity_mismatch)?;
    if let Some(policy) = node.retry {
        return Ok(Source::Inline(policy.max_attempts));
    }
    Ok(match retry_policy_value(node, workflow, frame)? {
        Some(value) => Source::Slot(value),
        None => Source::Default,
    })
}

fn retry_policy_value(
    node: &vb_core::workflow::CompiledNode,
    workflow: &CompiledWorkflow,
    frame: Option<&RunFrame>,
) -> RuntimeResult<Option<i64>> {
    let Some(next) = node
        .routing
        .next
        .step()
        .and_then(|step| workflow.node(step))
    else {
        return Ok(None);
    };
    let CompiledNodeKind::RetryCheck { policy_slot, .. } = &next.kind else {
        return Ok(None);
    };
    let value = frame
        .ok_or_else(action_capacity_mismatch)?
        .read_slot(*policy_slot)
        .map_err(|_| action_capacity_mismatch())?;
    let SlotValue::I64(value) = *value else {
        return Err(action_capacity_mismatch());
    };
    Ok(Some(value))
}

}

#[path = "crates/vb_runtime/src/runtime/recovery_product.rs"]
mod recovery_product {
impl Runtime {
    fn recovered_boundary(
        mut evidence: RecoveredSeedEvidence,
        rows: &RunRows,
        workflow: &CompiledWorkflow,
    ) -> RuntimeResult<(RecoveredSeedEvidence, crate::recovery::RecoveredRunBoundary)> {
        let boundary = Self::recovered_boundary_from_rows(&evidence.seed, rows, workflow)?;
        if evidence.complete_frame.is_none() {
            evidence.summary_counters =
                crate::recovery::RecoveredFrameCounters::of(&rows.charge, workflow)?;
        }
        attempts::validate_pending_action_capacity(
            boundary,
            workflow,
            evidence.complete_frame.as_ref(),
        )?;
        Ok((evidence, boundary))
    }
}
}
