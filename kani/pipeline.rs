
#![forbid(unsafe_code)]

use vb_core::action::{ActionContract, Idempotency, RetrySafety, SideEffect};
use vb_core::ids::ActionId;
use vb_core::workflow::{CompiledNodeKind, WorkflowParts};
use vb_validate::shared::{validate_with_contracts, ValidationPipeline};

fn make_contract(action_id: u16) -> ActionContract {
    ActionContract {
        id: ActionId::new(action_id),
        input_slot_count: 1,
        output_slot_count: 1,
        max_input_bytes: 1024,
        max_output_bytes: 1024,
        timeout_ms: 5000,
        idempotency: Idempotency::DeterministicPure,
        side_effect: SideEffect::None,
        retry_safety: RetrySafety::Safe,
        required_capabilities: Box::new([]),
    }
}

#[kani::proof]
fn kani_pipeline_composition_soundness() {
    let parts: WorkflowParts = kani::any();

    let mut action_ids: Vec<u16> = Vec::new();
    for node in parts.nodes.iter() {
        if let CompiledNodeKind::Do { action, .. } = &node.kind {
            let id_val = action.get();
            if !action_ids.contains(&id_val) {
                action_ids.push(id_val);
            }
        }
    }

    let contracts: Vec<ActionContract> = action_ids
        .iter()
        .map(|id| make_contract(*id))
        .collect();

    let pipeline = ValidationPipeline::default();
    let result = pipeline.validate_with_contracts(&parts, &contracts);

    if result.is_ok() {
        kani::assert(
            parts.entry.as_usize() < parts.nodes.len(),
            "entry must be valid when validation passes",
        );
    }
}
