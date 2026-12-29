const CALLS: [&str; 2] = ["recovery_owned_candidate::immediate", "recovery_owned_candidate::eligible"];
#[path = "crates/vb_runtime/src/runtime/recovery_seed/owned.rs"]
mod owned {
fn is_owned_replay_candidate(
    workflow: &CompiledWorkflow,
    retained_inputs: &crate::recovery::RecoveredRetainedInputs,
    input_store: Option<&vb_core::value_store::ValueStoreCheckpointV1>,
) -> bool {
    let controls = vb_storage::recovery::is_owned_for_each_contract(workflow);
    let inputs = !controls
        && vb_storage::recovery::is_owned_input_replay_contract(
            workflow,
            retained_inputs.initial_inputs(),
            input_store,
        );
    // Preserve the original short circuit: the scan is a fallback only.
    let retry = !controls
        && !inputs
        && (0..workflow.node_count()).any(|raw| {
            workflow
                .node(vb_core::StepIdx::new(raw))
                .is_some_and(|node| {
                    recovery_owned_candidate::immediate(
                        matches!(node.kind, vb_core::CompiledNodeKind::Do { .. }),
                        node.retry.map(|policy| policy.delay_ms),
                    )
                })
        });
    recovery_owned_candidate::eligible(controls, inputs, retry)
}
}
