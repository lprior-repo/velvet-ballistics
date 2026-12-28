const CALLS: [&str; 2] = ["secret_policy::untouched", "secret_policy::root_valid"];

#[path = "crates/vb_core/src/workflow/source_metadata/secrets.rs"]
mod secrets {
fn check_roots(
    workflow: &CompiledWorkflow,
    roots: &[(SlotIdx, SlotValue, Taint)],
    runtime: bool,
) -> CoreResult<()> {
    let Some(metadata) = workflow.source_metadata() else {
        return Ok(());
    };
    for binding in metadata.secret_requirements() {
        let Some(slot) = binding.slot() else {
            continue;
        };
        let found = roots.iter().find(|(candidate, _, _)| *candidate == slot);
        if !super::super::secret_policy::root_valid(
            runtime,
            found.is_some(),
            found.is_some_and(|(_, value, _)| *value == SlotValue::Symbol(binding.requirement())),
            found.is_some_and(|(_, _, taint)| *taint == Taint::Secret),
        ) {
            return Err(CoreError::InternalInvariantViolation {
                reason: "secret_input_binding".into(),
            });
        }
    }
    Ok(())
}
fn writes(parts: &WorkflowParts, node: &crate::CompiledNode, slot: SlotIdx) -> bool {
    if !super::super::secret_policy::untouched(
        node.output.slot() == Some(slot),
        node.routing.error.error_slot() == Some(slot),
    ) {
        return true;
    }
    match node.kind {
        K::ForEachStart { item_slot, .. } | K::ForEachConcurrentStart { item_slot, .. } => {
            item_slot == slot
        }
        K::ForEachNext { iterator_slot, .. } | K::ReduceNext { iterator_slot, .. } => {
            iterator_slot == slot
        }
        K::TogetherBranch { accumulator, .. } | K::TogetherJoin { accumulator, .. } => {
            accumulator == slot
        }
        K::CollectStart { source, .. } => node.output.slot().is_none() && source == slot,
        K::CollectNext { collector_slot, .. } => collector_slot == slot,
        K::ReduceStart {
            input, accumulator, ..
        } => input == slot || accumulator == slot,
        K::RepeatCheck { attempt_slot, .. } => attempt_slot == slot,
        K::RetryCheck { policy_slot, .. } => policy_slot == slot,
        K::Ask { .. } => node
            .routing
            .next
            .step()
            .and_then(|next| parts.nodes.get(next.as_usize()))
            .is_some_and(|resume| matches!(resume.kind, K::AskResume {answer} if answer == slot)),
        K::ErrorHandler { error_slot, .. } => error_slot.slot() == Some(slot),
        K::Nop
        | K::SetConst { .. }
        | K::Copy { .. }
        | K::EvalExpr { .. }
        | K::BuildObject { .. }
        | K::BuildList { .. }
        | K::Do { .. }
        | K::Choose { .. }
        | K::ChooseSlot { .. }
        | K::ForEachJoin { .. }
        | K::TogetherStart { .. }
        | K::CollectPage { .. }
        | K::CollectFinish { .. }
        | K::ReduceFinish { .. }
        | K::RepeatStart { .. }
        | K::RepeatAttempt { .. }
        | K::RepeatFinish { .. }
        | K::WaitUntil { .. }
        | K::WaitEvent { .. }
        | K::AskResume { .. }
        | K::Jump { .. }
        | K::Finish { .. }
        | K::TogetherConcurrentStart { .. }
        | K::FirstSuccessStart { .. }
        | K::ConcurrentLaneEnd { .. }
        | K::ConcurrentGroupJoin { .. } => false,
    }
}
}
