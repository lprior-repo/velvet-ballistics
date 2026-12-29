const CALLS: [&str; 2] = ["recovery_pending_layout::slots", "recovery_pending_layout::abi"];
#[path = "crates/vb_runtime/src/recovery/full/pending/validate.rs"]
mod validate {
fn validate_pending_action_slots(
    ticket: ActionTicket,
    input: SlotIdx,
    output: SlotIdx,
    workflow: &CompiledWorkflow,
) -> RuntimeResult<()> {
    let layout = workflow.node(ticket.step).and_then(|node| match node.kind {
        CompiledNodeKind::Do { action, input } => node
            .output
            .slot()
            .map(|output| (action.get(), input.get(), output.get())),
        _ => None,
    });
    if recovery_pending_layout::slots(layout, ticket.action.get(), input.get(), output.get()) {
        Ok(())
    } else {
        Err(cannot_resume_error("pending_actions"))
    }
}

pub(super) fn validate_pending_action_abi(
    action: ActionId,
    found: WorkflowDigest,
    expected_action_abi_digests: &[(ActionId, WorkflowDigest)],
) -> RuntimeResult<()> {
    let found_zero = found.as_bytes() == [0u8; 32];
    let expected = if found_zero {
        None
    } else {
        expected_action_abi_digest(action, expected_action_abi_digests)
            .map(|pin| (pin.as_bytes() != [0u8; 32], pin == found))
    };
    match recovery_pending_layout::abi(found_zero, expected) {
        Abi::Missing => Err(cannot_resume_error("action_abi_digests_missing")),
        Abi::Mismatch => Err(cannot_resume_error("action_abi_digest_mismatch")),
        Abi::Match => Ok(()),
    }
}

fn expected_action_abi_digest(
    action: ActionId,
    expected_action_abi_digests: &[(ActionId, WorkflowDigest)],
) -> Option<WorkflowDigest> {
    expected_action_abi_digests.iter().find_map(
        |(id, digest)| {
            if *id == action { Some(*digest) } else { None }
        },
    )
}

}
