#![forbid(unsafe_code)]

use super::*;
use crate::server::trace::tests::chain_workflow;
use proptest::prelude::*;

struct Resolution(Result<CompiledWorkflow, WorkflowResolutionError>);

impl WorkflowResolver for Resolution {
    fn resolve_workflow(
        &mut self,
        _: vb_core::WorkflowDigest,
    ) -> Result<CompiledWorkflow, WorkflowResolutionError> {
        self.0.clone()
    }
}

#[test]
fn resolution_precedes_input_decoding() -> proptest::test_runner::TestCaseResult {
    use WorkflowResolutionError::{InvalidArtifact, NotFound, Required};
    let workflow = chain_workflow()?;
    let mut digest = workflow.digest().as_bytes();
    digest[31] ^= 1;
    let mut submit = SubmitRunPayload {
        run_id: vb_core::RunId::new(42),
        workflow: vb_core::WorkflowDigest::from_bytes(digest),
        input: vec![0xff],
    };
    for (result, response) in [
        (Err(Required), IpcResponse::WorkflowResolutionRequired),
        (Err(NotFound), IpcResponse::WorkflowResolutionUnsupported),
        (
            Err(InvalidArtifact),
            IpcResponse::WorkflowResolutionUnsupported,
        ),
        (Ok(workflow.clone()), IpcResponse::WorkflowDigestMismatch),
    ] {
        let error = resolve_submission(&submit, &mut Resolution(result)).err();
        prop_assert_eq!(error, Some(response));
    }
    submit.workflow = workflow.digest();
    let error = resolve_submission(&submit, &mut Resolution(Ok(workflow))).err();
    let malformed = matches!(error, Some(IpcResponse::PayloadError { .. }));
    prop_assert!(malformed);
    Ok(())
}

proptest! {
    #[test]
    fn positional_values_bind_declared_slots(number in any::<i64>(), flag in any::<bool>()) {
        use vb_core::workflow::{CompiledInputConstraint, CompiledInputSlot, InputSlotKind};

        let mut parts = chain_workflow()?.to_parts();
        parts.slot_count = 4;
        parts.input_slots = Box::new([
            CompiledInputSlot {
                slot: SlotIdx::new(1),
                kind: InputSlotKind::I64,
                constraint: CompiledInputConstraint::required(),
            },
            CompiledInputSlot {
                slot: SlotIdx::new(3),
                kind: InputSlotKind::Bool,
                constraint: CompiledInputConstraint {
                    default_value: Some(SlotValue::Bool(!flag)),
                    ..CompiledInputConstraint::unconstrained()
                },
            },
        ]);
        let workflow = CompiledWorkflow::try_from_parts(parts)?;
        let first = SlotValue::I64(number);
        let second = SlotValue::Bool(flag);
        for (values, expected) in [(&[first][..], !flag), (&[first, second][..], flag)] {
            let wire = postcard::to_allocvec(values)?;
            let mapped = map_submit_inputs(&workflow, &wire);
            prop_assert_eq!(mapped.as_deref().ok(), Some(&[
                (SlotIdx::new(1), first), (SlotIdx::new(3), SlotValue::Bool(expected)),
            ][..]));
        }
        for invalid in [&[][..], &[second], &[first, first], &[first, second, second]] {
            let wire = postcard::to_allocvec(invalid)?;
            let refused = matches!(map_submit_inputs(&workflow, &wire), Err(IpcResponse::PayloadError { .. }));
            prop_assert!(refused);
        }
    }

    #[test]
    fn zero_input_workflow_accepts_only_empty_vector(
        items in prop::collection::vec(any::<i64>(), 0..8),
        tail in prop::collection::vec(any::<u8>(), 0..5),
    ) {
        let workflow = chain_workflow()?;
        prop_assert!(workflow.input_slots().is_empty());
        let values: Vec<_> = items.into_iter().map(SlotValue::I64).collect();
        let mut bytes = postcard::to_allocvec(&values)?;
        bytes.extend_from_slice(&tail);
        let result = map_submit_inputs(&workflow, &bytes);
        if values.is_empty() && tail.is_empty() {
            prop_assert!(result.is_ok_and(|mapped| mapped.is_empty()));
            prop_assert!(map_submit_inputs(&workflow, &[]).is_ok_and(|mapped| mapped.is_empty()));
        } else {
            let refused = matches!(result, Err(IpcResponse::PayloadError { .. }));
            prop_assert!(refused);
        }
    }
}
