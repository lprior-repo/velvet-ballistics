use super::{E, PendingTickets, RecoveredPendingActionTicket};
use proptest::{prop_assert_eq, test_runner::TestCaseResult};
use vb_core::action::{ActionTicket, compute_action_idempotency_key};
use vb_core::ids::{ActionId, RunId, SeqNo, SlotIdx, StepIdx, WorkflowDigest};
use vb_core::workflow::{
    CompiledNodeKind, CompiledWorkflow, ResourceContract, WorkflowParts, node,
};
use vb_storage::EventSeq;

const ACTION: ActionId = ActionId::new(0);
const RUN: RunId = RunId::new(7715);
const INPUT: SlotIdx = SlotIdx::ZERO;
const OUTPUT: SlotIdx = SlotIdx::new(1);

fn workflow() -> Result<CompiledWorkflow, String> {
    let next = StepIdx::new(1);
    let invoke = CompiledNodeKind::Do {
        action: ACTION,
        input: INPUT,
    };
    let finish = CompiledNodeKind::Finish { result: OUTPUT };
    let mut parts = WorkflowParts {
        name: "pending_output".into(),
        source_metadata: None,
        semantic_source_identity: None,
        digest: WorkflowDigest::from_bytes([0; 32]),
        nodes: Box::new([
            node(StepIdx::ZERO, invoke, Some(OUTPUT), Some(next)),
            node(next, finish, None, None),
        ]),
        input_slots: Box::new([vb_core::CompiledInputSlot {
            slot: INPUT,
            kind: vb_core::InputSlotKind::Any,
            constraint: vb_core::CompiledInputConstraint::required(),
        }]),
        slot_count: 2,
        entry: StepIdx::ZERO,
        resource_contract: ResourceContract::DEFAULT,
        symbols_count: 0,
        step_names: Box::new([]),
        expressions: Box::new([]),
        accessors: Box::new([]),
        constants: Box::new([]),
    };
    let bytes = postcard::to_allocvec(&parts).map_err(|e| e.to_string())?;
    parts.digest = WorkflowDigest::from_bytes(blake3::hash(&bytes).into());
    CompiledWorkflow::try_from_parts(parts).map_err(|e| e.to_string())
}

fn ticket() -> ActionTicket {
    ActionTicket {
        run: RUN,
        step: StepIdx::ZERO,
        seq: SeqNo::ZERO,
        action: ACTION,
        run_attempt: 1,
        attempt: 1,
        capacity: 1,
        fencing_token: 0,
        idempotency_key: compute_action_idempotency_key(RUN, 1, SeqNo::ZERO, ACTION),
    }
}

#[test]
fn wrong_output_blocks_storage_even_after_correct_schedule() -> TestCaseResult {
    let plan = workflow().map_err(proptest::test_runner::TestCaseError::fail)?;
    let abi = WorkflowDigest::from_bytes([0x55; 32]);
    let schedule = |seq, output| E::ActionScheduledTicket {
        run: RUN,
        seq,
        ticket: ticket(),
        input: INPUT,
        output,
        action_abi_digest: abi,
    };
    let seq = EventSeq::new(3);
    let correct = schedule(seq, OUTPUT);
    let mut valid = PendingTickets::default();
    valid.push(&correct, RUN, &plan, &[(ACTION, abi)]);
    let expected = RecoveredPendingActionTicket::new(seq, ticket(), INPUT, OUTPUT, abi);
    prop_assert_eq!(valid.stored(), Some(vec![expected]));

    // pending() reports the same error for absent and refused tickets.
    // Only the empty prefix, not a refused prefix, may be stored as empty.
    let mut refused = PendingTickets::default();
    prop_assert_eq!(refused.stored(), Some(Vec::new()));
    refused.push(
        &schedule(EventSeq::new(2), INPUT),
        RUN,
        &plan,
        &[(ACTION, abi)],
    );
    prop_assert_eq!(refused.stored(), None);
    refused.push(&correct, RUN, &plan, &[(ACTION, abi)]);
    prop_assert_eq!(refused.stored(), None);
    Ok(())
}
