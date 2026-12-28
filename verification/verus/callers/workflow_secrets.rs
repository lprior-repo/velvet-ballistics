const CALLS: [&str; 4] = ["secret_policy::untouched", "secret_policy::root_valid", "secret_policy::changes", "secret_policy::moves"];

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

#[path = "crates/vb_core/src/workflow/cursor_ownership.rs"]
mod cursor_ownership {
fn writes_slot(parts: &WorkflowParts, node: &CompiledNode, slot: SlotIdx) -> bool {
    let output = node.output.slot();
    match node.kind {
        K::ForEachConcurrentStart { .. }
        | K::TogetherConcurrentStart { .. }
        | K::FirstSuccessStart { .. }
        | K::ConcurrentLaneEnd { .. } => false,
        K::ConcurrentGroupJoin { .. } => output == Some(slot),
        K::SetConst { .. }
        | K::EvalExpr { .. }
        | K::BuildObject { .. }
        | K::BuildList { .. }
        | K::Do { .. }
        | K::TogetherStart { .. }
        | K::RepeatStart { .. } => output == Some(slot),
        K::Copy { source }
        | K::ForEachJoin { output: source }
        | K::CollectFinish {
            collector_slot: source,
        }
        | K::ReduceFinish {
            accumulator: source,
        }
        | K::RepeatFinish { result: source }
        | K::AskResume { answer: source } => {
            super::secret_policy::changes(output == Some(slot), source == slot)
        }
        K::ForEachStart { item_slot, .. } => output == Some(slot) || item_slot == slot,
        K::ReduceStart {
            input, accumulator, ..
        } => output == Some(slot) || input == slot || accumulator == slot,
        K::ForEachNext { iterator_slot, .. } | K::ReduceNext { iterator_slot, .. } => {
            output == Some(slot) || iterator_slot == slot
        }
        K::TogetherBranch {
            branch,
            accumulator,
            ..
        } => branch.get() != 0 && accumulator == slot,
        K::TogetherJoin { accumulator, .. } => output.is_some_and(|out| {
            super::secret_policy::moves(out == accumulator, out == slot, accumulator == slot)
        }),
        K::CollectStart { source, .. } => output.map_or(source, core::convert::identity) == slot,
        K::CollectNext { collector_slot, .. } => collector_slot == slot,
        K::RepeatCheck { attempt_slot, .. } => attempt_slot == slot,
        K::RetryCheck { policy_slot, .. } => policy_slot == slot,
        K::Ask { .. } => node
            .routing
            .next
            .step()
            .and_then(|next| parts.nodes.get(next.as_usize()))
            .is_some_and(|resume| matches!(resume.kind, K::AskResume { answer } if answer == slot)),
        K::Nop
        | K::Choose { .. }
        | K::ChooseSlot { .. }
        | K::CollectPage { .. }
        | K::RepeatAttempt { .. }
        | K::WaitUntil { .. }
        | K::WaitEvent { .. }
        | K::ErrorHandler { .. }
        | K::Jump { .. }
        | K::Finish { .. } => false,
    }
}
}
