use vb_core::action::{ActionTicket, compute_action_idempotency_key};
use vb_core::frame::RunFrame;
use vb_core::value_store::ValueStore;
use vb_core::workflow::{
    CompiledNodeKind, CompiledWorkflow, ResourceContract, WorkflowParts, node,
};
use vb_core::{
    ActionId, CompiledInputConstraint, CompiledInputSlot, InputSlotKind, RunId, SeqNo, SlotIdx,
    StepIdx, WorkflowDigest,
};
use vb_runtime::primitives::collect::CollectStates;
use vb_runtime::shard::types::{RegisteredExecutionMode, RunState};

pub fn drive(data: &[u8], mut step: impl FnMut(&mut RunState, ActionTicket, u16) -> u16) {
    let run = RunId::new(1);
    let action = ActionId::new(0);
    let input = SlotIdx::ZERO;
    let workflow = CompiledWorkflow::try_from_parts(WorkflowParts {
        name: Box::from("retry"),
        semantic_source_identity: None,
        source_metadata: None,
        digest: WorkflowDigest::from_bytes([1; 32]),
        nodes: Box::from([node(
            StepIdx::ZERO,
            CompiledNodeKind::Do { action, input },
            None,
            None,
        )]),
        expressions: Box::new([]),
        accessors: Box::new([]),
        constants: Box::new([]),
        slot_count: 1,
        symbols_count: 0,
        entry: StepIdx::ZERO,
        step_names: Box::new([]),
        input_slots: Box::from([CompiledInputSlot {
            slot: input,
            kind: InputSlotKind::Any,
            constraint: CompiledInputConstraint::required(),
        }]),
        resource_contract: ResourceContract::DEFAULT,
    });
    let frame = RunFrame::new(run, StepIdx::ZERO, 1, 1);
    assert!(
        workflow.is_ok() && frame.is_ok(),
        "retry setup: {workflow:?}, {frame:?}"
    );
    let (Ok(workflow), Ok(frame)) = (workflow, frame) else {
        return;
    };
    let mut state = RunState {
        run_attempt: core::num::NonZeroU16::MIN,
        registered_execution: RegisteredExecutionMode::Live,
        frame,
        workflow,
        store: ValueStore::new(),
        action_attempts: Box::new([0]),
        admission: None,
        collect_states: CollectStates::new(),
        journal_bytes_written: 0,
        run_started_millis: None,
        action_contracts: Box::new([]),
    };
    assert_eq!(state.frame.mark_running(StepIdx::ZERO), Ok(()));
    let mut current = 0;
    let first = [1, 0, 3, 0, 0];
    for bytes in std::iter::once(first.as_slice()).chain(data.chunks(5).take(8)) {
        let byte = |i| bytes.get(i).copied().unwrap_or(0);
        let ticket = ActionTicket {
            run,
            run_attempt: 1,
            action,
            seq: SeqNo::ZERO,
            step: StepIdx::new(u16::from(byte(4) & 1)),
            attempt: u16::from_le_bytes([byte(0), byte(1)]),
            capacity: u16::from_le_bytes([byte(2), byte(3)]),
            idempotency_key: compute_action_idempotency_key(run, 1, SeqNo::ZERO, action),
            fencing_token: 1,
        };
        current = step(&mut state, ticket, current);
        assert_eq!(&*state.action_attempts, &[current]);
    }
}
