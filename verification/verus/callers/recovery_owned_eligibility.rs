const CALLS: [&str; 3] = [
    "owned_eligibility::advance",
    "owned_eligibility::needs_store",
    "owned_eligibility::selected",
];

#[path = "crates/vb_storage/src/recovery/replay/owned_for_each.rs"]
mod owned_for_each {
fn only_replay_recovers(
    events: &[JournalEvent],
    plan: &CompiledWorkflow,
    initial_inputs: &[(SlotIdx, SlotValue, Taint)],
    store_checkpoint: Option<&ValueStoreCheckpointV1>,
) -> bool {
    is_owned_for_each_contract(plan)
        || is_owned_input_replay_contract(plan, initial_inputs, store_checkpoint)
        || supported_route::has_selected_immediate_retry(events, plan)
}

fn can_replay_owned_trace(
    events: &[JournalEvent],
    plan: &CompiledWorkflow,
    initial_inputs: &[(SlotIdx, SlotValue, Taint)],
    store_checkpoint: Option<&ValueStoreCheckpointV1>,
) -> bool {
    let routed = supported_route::routed_a_failure(events) && eligibility(plan).is_some();
    let mandatory = !routed && only_replay_recovers(events, plan, initial_inputs, store_checkpoint);
    owned_eligibility::selected(routed, mandatory)
        && replays_rows(events, plan, initial_inputs, store_checkpoint)
}

fn replays_rows(
    events: &[JournalEvent],
    plan: &CompiledWorkflow,
    initial_inputs: &[(SlotIdx, SlotValue, Taint)],
    store_checkpoint: Option<&ValueStoreCheckpointV1>,
) -> bool {
    !events
        .iter()
        .any(super::owned_for_each_summary::unsupported_replay_event)
        && !(store_checkpoint.is_none()
            && supported_route::retained_roots_need_checkpoint(plan, initial_inputs))
}

fn retained_handles_require_store(initial_inputs: &[(SlotIdx, SlotValue, Taint)]) -> bool {
    initial_inputs.iter().any(|(_, value, _)| {
        owned_eligibility::needs_store(
            matches!(value, SlotValue::Symbol(_)),
            matches!(value, SlotValue::List(_)),
            matches!(value, SlotValue::Object(_)),
            matches!(value, SlotValue::Blob(_)),
        )
    })
}

fn eligibility(plan: &CompiledWorkflow) -> Option<bool> {
    (0..plan.node_count()).try_fold(false, |saw_control, raw| {
        let node = plan.node(StepIdx::new(raw))?;
        let valid_route = supported_route::supports(node);
        let kind = if valid_route && !saw_control {
            owned_node_kind(&node.kind)
        } else {
            None
        };
        owned_eligibility::advance(saw_control, valid_route, kind)
    })
}

fn owned_node_kind(kind: &K) -> Option<bool> {
    match kind {
        K::ForEachConcurrentStart { .. }
        | K::ConcurrentLaneEnd { .. }
        | K::ConcurrentGroupJoin { .. }
        | K::ForEachStart { .. }
        | K::ForEachNext { .. }
        | K::ForEachJoin { .. }
        | K::ReduceStart { .. }
        | K::ReduceNext { .. }
        | K::ReduceFinish { .. }
        | K::TogetherStart { .. }
        | K::TogetherBranch { .. }
        | K::TogetherJoin { .. }
        | K::RepeatStart { .. }
        | K::RepeatAttempt { .. }
        | K::RepeatCheck { .. }
        | K::RepeatFinish { .. }
        | K::CollectStart { .. }
        | K::CollectPage { .. }
        | K::CollectNext { .. }
        | K::CollectFinish { .. } => Some(true),
        K::Ask { .. }
        | K::AskResume { .. }
        | K::Do { .. }
        | K::WaitUntil { .. }
        | K::WaitEvent { .. }
        | K::Nop
        | K::SetConst { .. }
        | K::Copy { .. }
        | K::EvalExpr { .. }
        | K::BuildObject { .. }
        | K::BuildList { .. }
        | K::Choose { .. }
        | K::ChooseSlot { .. }
        | K::Jump { .. }
        | K::Finish { .. } => Some(false),
        _ => None,
    }
}

}
