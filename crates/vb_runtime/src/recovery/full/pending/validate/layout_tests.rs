use super::*;
use vb_core::action::compute_action_idempotency_key;
use vb_core::ids::{SeqNo, StepIdx};
use vb_core::workflow::{ResourceContract, WorkflowParts, node};

#[test]
fn pending_abi_distinguishes_missing_from_mismatch() {
    let action = ActionId::new(17);
    let other = ActionId::new(18);
    let zero = WorkflowDigest::from_bytes([0; 32]);
    let digest = WorkflowDigest::from_bytes([42; 32]);
    let different = WorkflowDigest::from_bytes([43; 32]);
    let missing = "action_abi_digests_missing";
    let mismatch = "action_abi_digest_mismatch";
    for (found, expected, refusal) in [
        (zero, vec![(action, zero)], Some(missing)),
        (zero, vec![(action, digest)], Some(missing)),
        (digest, vec![(other, digest)], Some(missing)),
        (digest, vec![(action, zero)], Some(mismatch)),
        (
            digest,
            vec![(action, different), (action, digest)],
            Some(mismatch),
        ),
        (digest, vec![(other, different), (action, digest)], None),
    ] {
        assert_eq!(
            validate_pending_action_abi(action, found, &expected),
            refusal.map_or(Ok(()), |reason| Err(cannot_resume_error(reason)))
        );
    }
}
fn do_workflow(action: ActionId) -> Result<CompiledWorkflow, String> {
    let mut parts = WorkflowParts {
        semantic_source_identity: None,
        source_metadata: None,
        name: Box::<str>::from("pending_ticket_test"),
        input_slots: Box::from([vb_core::CompiledInputSlot {
            slot: SlotIdx::ZERO,
            kind: vb_core::InputSlotKind::Any,
            constraint: vb_core::CompiledInputConstraint::required(),
        }]),
        digest: WorkflowDigest::from_bytes([0u8; 32]),
        nodes: Box::new([
            node(
                StepIdx::ZERO,
                CompiledNodeKind::Do {
                    action,
                    input: SlotIdx::ZERO,
                },
                Some(SlotIdx::new(1)),
                Some(StepIdx::new(1)),
            ),
            node(
                StepIdx::new(1),
                CompiledNodeKind::Finish {
                    result: SlotIdx::new(1),
                },
                None,
                None,
            ),
        ]),
        expressions: Box::new([]),
        accessors: Box::new([]),
        constants: Box::new([]),
        slot_count: 2,
        symbols_count: 0,
        entry: StepIdx::ZERO,
        resource_contract: ResourceContract::DEFAULT,
        step_names: Box::new([]),
    };
    let bytes = postcard::to_allocvec(&parts).map_err(|error| error.to_string())?;
    parts.digest = WorkflowDigest::from_bytes(blake3::hash(&bytes).into());
    CompiledWorkflow::try_from_parts(parts).map_err(|error| error.to_string())
}
#[test]
fn pending_slots_require_the_exact_do_node() -> Result<(), Box<dyn std::error::Error>> {
    let workflow = do_workflow(ActionId::new(17))?;
    for (step, id, input, output, valid) in [
        (0, 17, 0, 1, true),
        (0, 18, 0, 1, false),
        (0, 17, 1, 1, false),
        (0, 17, 0, 0, false),
        (1, 17, 0, 1, false),
        (2, 17, 0, 1, false),
    ] {
        let action = ActionId::new(id);
        let run = RunId::new(1);
        let seq = SeqNo::new(1);
        let ticket = ActionTicket {
            run,
            step: StepIdx::new(step),
            seq,
            action,
            attempt: 1,
            run_attempt: 1,
            capacity: 1,
            fencing_token: 1,
            idempotency_key: compute_action_idempotency_key(run, 1, seq, action),
        };
        let result = validate_pending_action_slots(
            ticket,
            SlotIdx::new(input),
            SlotIdx::new(output),
            &workflow,
        );
        check_assert_eq!(
            result,
            if valid {
                Ok(())
            } else {
                Err(cannot_resume_error("pending_actions"))
            }
        );
    }
    Ok(())
}
