use vb_core::action::{ActionContract, ActionName, Idempotency, RetrySafety, SideEffect};
use vb_core::capability::{Capability, CapabilitySet};
use vb_core::ids::ActionId;

pub(crate) fn contracts_through(max_action: ActionId) -> Box<[ActionContract]> {
    let target = max_action.get();
    let mut contracts = Vec::new();
    let mut id = 0u16;
    loop {
        let current = ActionId::new(id);
        let name = ActionName::from_static_infallible("test-action");
        contracts.push(ActionContract {
            id: current,
            name,
            input_slot_count: 1,
            output_slot_count: 1,
            max_input_bytes: 1024,
            max_output_bytes: 1024,
            timeout_ms: 5000,
            idempotency: Idempotency::DeterministicPure,
            side_effect: SideEffect::None,
            retry_safety: RetrySafety::Safe,
            required_capabilities: Box::new([Capability::new(
                "__contract_required__".into(),
                current,
            )]),
        });
        if id == target {
            break;
        }
        id = id.saturating_add(1);
    }
    contracts.into_boxed_slice()
}

pub(crate) fn contract_capability_for(action: ActionId) -> CapabilitySet {
    CapabilitySet::from_grants(Box::new([Capability::new(
        "__contract_required__".into(),
        action,
    )]))
}

/// Recreate the old terminal Do and separately remove its output. Both
/// malformed graphs must fail validation at the dispatch, not at submission.
pub(crate) fn check_suspended_trace_fixture(
    workflow: Option<vb_core::workflow::CompiledWorkflow>,
) -> Result<(), &'static str> {
    use vb_core::ids::SlotIdx;
    use vb_core::workflow::CompiledNodeKind;

    let mut parts = workflow
        .ok_or("suspended trace fixture must compile")?
        .to_parts();
    let [dispatch, finish] = parts.nodes.as_mut() else {
        return Err("expected one dispatch followed by finish");
    };
    if dispatch.routing.next.step() != Some(finish.id) {
        return Err("dispatch must continue at the finish node");
    }
    if finish.kind
        != (CompiledNodeKind::Finish {
            result: SlotIdx::ZERO,
        })
    {
        return Err("finish must return slot zero");
    }
    let mut terminal = dispatch.clone();
    terminal.routing.next = None.into();
    dispatch.output = None.into();
    assert_unfinishable_dispatch(parts.clone());
    parts.nodes = Box::from([terminal]);
    assert_unfinishable_dispatch(parts);
    Ok(())
}

fn assert_unfinishable_dispatch(parts: vb_core::workflow::WorkflowParts) {
    use vb_core::workflow::{CompiledWorkflow, WorkflowError};

    assert_eq!(
        CompiledWorkflow::try_from_parts(parts).err(),
        Some(WorkflowError::UnfinishableNode {
            step: vb_core::ids::StepIdx::ZERO
        })
    );
}
