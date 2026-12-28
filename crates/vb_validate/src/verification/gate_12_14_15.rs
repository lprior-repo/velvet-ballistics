#![forbid(unsafe_code)]
use super::{
    kani_gate_08_accessor::workflow_parts_with_accessors, kani_idempotency_contract::contract,
};
use crate::{ValidationError, gates::validate_gate_12_action_contract_completeness};
use vb_core::ids::{ActionId, SlotIdx, StepIdx};
use vb_core::workflow::{CompiledNodeKind as Kind, node};
use vb_core::workflow::{SlotFlowError, SlotFlowFailure};

#[kani::proof]
// Two nodes plus the loop exit. The contract and collected Do ID
// slices contain at most one entry and the capability slice is empty.
#[kani::unwind(3)]
fn kani_gate_12_do_to_contract() {
    let contract = contract();
    let action: ActionId = kani::any();
    let mut parts = workflow_parts_with_accessors(Box::new([]), 1, 0);
    parts.nodes = Box::new([
        node(
            StepIdx::ZERO,
            Kind::Do {
                action,
                input: SlotIdx::ZERO,
            },
            None,
            Some(StepIdx::new(1)),
        ),
        node(
            StepIdx::new(1),
            Kind::Finish {
                result: SlotIdx::ZERO,
            },
            None,
            None,
        ),
    ]);
    let result =
        validate_gate_12_action_contract_completeness(&parts, std::slice::from_ref(&contract));
    if action == contract.id {
        assert!(result.is_ok());
    } else {
        assert!(
            matches!(result, Err(ValidationError::ActionContractMissing { action_id, node_index: 0 })
                if action_id == usize::from(action.get()))
        );
    }
    std::mem::forget(parts);
}

#[kani::proof]
// One node and one contract, each with its final iterator check.
// Both the Do ID and capability slices are empty.
#[kani::unwind(2)]
fn kani_gate_12_contract_to_do() {
    let contract = contract();
    let mut parts = workflow_parts_with_accessors(Box::new([]), 1, 0);
    parts.nodes = Box::new([node(
        StepIdx::ZERO,
        Kind::Finish {
            result: SlotIdx::ZERO,
        },
        None,
        None,
    )]);
    let result =
        validate_gate_12_action_contract_completeness(&parts, std::slice::from_ref(&contract));
    assert!(
        matches!(result, Err(ValidationError::ActionContractOrphan { action_id })
            if action_id == usize::from(contract.id.get()))
    );
    std::mem::forget(parts);
}

#[kani::proof]
// The upstream solver owns writer compatibility. Exercise both reports
// with arbitrary step and slot IDs, including the original slot zero.
#[kani::unwind(4)]
fn kani_gate_14_multi_writer_compatible() {
    let compatible: bool = kani::any();
    let slot: SlotIdx = kani::any();
    let flow = if compatible {
        Ok(())
    } else {
        Err(SlotFlowError {
            step: kani::any(),
            slot: Some(slot),
            reason: SlotFlowFailure::ConflictingConstantWrites,
        })
    };
    let result = crate::gates::gate_14::map_slot_flow(flow);
    if compatible {
        assert!(result.is_ok());
    } else {
        assert_eq!(
            result,
            Err(ValidationError::SlotTypeInconsistency {
                slot: slot.as_usize()
            })
        );
    }
}

#[kani::proof]
fn kani_gate_15_nd_nodes_separated() {
    // Gate 15 checks resume edges, not adjacency. A suspension at index
    // one permits backward, self, valid forward and out-of-range targets.
    let resume: StepIdx = kani::any();
    let suspension = node(
        StepIdx::new(1),
        Kind::Do {
            action: ActionId::new(0),
            input: SlotIdx::ZERO,
        },
        None,
        Some(resume),
    );
    let result = crate::gate_15_resume::check_resume_target(1, &suspension, 3);
    if resume.get() == 2 {
        assert!(result.is_ok());
    } else {
        assert!(matches!(
            result,
            Err(
                crate::gate_15_resume::ResumeError::NodeKindConstraintViolation {
                    node_index: 1,
                    ..
                }
            )
        ));
    }
    std::mem::forget(suspension);
}
