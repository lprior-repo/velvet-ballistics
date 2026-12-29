use super::completed_tail_step;
use vb_core::{
    ActionId, ActionTicket, CompiledInputConstraint, CompiledInputSlot, CompiledNodeKind as Kind,
    CompiledWorkflow, Deadline, InputSlotKind, ResourceContract, RunId, SlotIdx, StepIdx, Taint,
    UtcTimestamp, WorkflowDigest, WorkflowParts, workflow::node,
};
use vb_storage::{DurableActionOutcome, EventSeq, JournalEvent as Event};
type Check<T = ()> = Result<T, Box<dyn std::error::Error>>;
const STEP: StepIdx = StepIdx::new(1);
const RUN: RunId = RunId::new(42);
const INPUT: SlotIdx = SlotIdx::ZERO;
const OUTPUT: SlotIdx = SlotIdx::new(1);

fn workflow(kind: Kind) -> Check<CompiledWorkflow> {
    Ok(CompiledWorkflow::try_from_parts(WorkflowParts {
        name: "tail".into(),
        digest: WorkflowDigest::from_bytes([0; 32]),
        semantic_source_identity: None,
        source_metadata: None,
        nodes: Box::new([
            node(
                StepIdx::ZERO,
                Kind::WaitUntil {
                    deadline_slot: INPUT,
                },
                None,
                Some(STEP),
            ),
            node(STEP, kind, Some(OUTPUT), Some(StepIdx::new(2))),
            node(StepIdx::new(2), Kind::Finish { result: INPUT }, None, None),
        ]),
        expressions: Box::default(),
        accessors: Box::default(),
        constants: Box::default(),
        slot_count: 2,
        symbols_count: 0,
        entry: StepIdx::ZERO,
        resource_contract: ResourceContract::DEFAULT,
        step_names: Box::default(),
        input_slots: [INPUT, OUTPUT]
            .into_iter()
            .map(|slot| CompiledInputSlot {
                slot,
                kind: InputSlotKind::Any,
                constraint: CompiledInputConstraint::required(),
            })
            .collect(),
    })?)
}

fn action() -> Event {
    Event::ActionCompletedEnvelope {
        run: RUN,
        seq: EventSeq::ZERO,
        ticket: ActionTicket {
            run: RUN,
            step: STEP,
            seq: vb_core::ids::SeqNo::new(1),
            action: ActionId::new(1),
            run_attempt: 1,
            attempt: 1,
            idempotency_key: 1,
            capacity: 1,
            fencing_token: 1,
        },
        output: OUTPUT,
        outcome: DurableActionOutcome::Ready,
        value: vec![],
        encoded_len: 0,
        taint: Taint::Clean,
        value_digest: [0; 32],
        action_abi_digest: WorkflowDigest::from_bytes([0; 32]),
    }
}

fn rows() -> [Event; 3] {
    [
        Event::StepSucceeded {
            run: RUN,
            seq: EventSeq::ZERO,
            step: STEP,
            output: OUTPUT,
        },
        Event::WaitResolvedEvent {
            run: RUN,
            seq: EventSeq::ZERO,
            step: STEP,
            attempt: 1,
        },
        action(),
    ]
}
#[test]

fn completion_requires_the_matching_node_and_deadline() -> Check {
    let cases = [
        (
            Kind::Ask {
                prompt: INPUT,
                timeout_slot: None.into(),
            },
            Some(0),
        ),
        (
            Kind::WaitUntil {
                deadline_slot: INPUT,
            },
            Some(1),
        ),
        (
            Kind::WaitEvent {
                event: INPUT,
                timeout_slot: Deadline::Slot(INPUT),
            },
            Some(1),
        ),
        (
            Kind::WaitEvent {
                event: INPUT,
                timeout_slot: None.into(),
            },
            None,
        ),
        (
            Kind::Do {
                action: ActionId::new(1),
                input: INPUT,
            },
            Some(2),
        ),
    ];
    for (kind, accepted) in cases {
        let plan = workflow(kind)?;
        for (index, row) in rows().into_iter().enumerate() {
            let events = [
                row,
                Event::RunResumed {
                    run: RUN,
                    seq: EventSeq::new(1),
                    timestamp: UtcTimestamp::UNIX_EPOCH,
                },
            ];
            check_assert_eq!(
                completed_tail_step(&events, &plan),
                (Some(index) == accepted).then_some(STEP),
                "{accepted:?} row {index}"
            );
        }
    }
    Ok(())
}
#[test]

fn later_moving_row_blocks_an_older_completion() -> Check {
    let plan = workflow(Kind::Do {
        action: ActionId::new(1),
        input: INPUT,
    })?;
    check_assert_eq!(completed_tail_step(&[], &plan), None);
    for step in [StepIdx::ZERO, StepIdx::new(u16::MAX)] {
        let events = [
            action(),
            Event::StepSucceeded {
                run: RUN,
                seq: EventSeq::new(1),
                step,
                output: OUTPUT,
            },
        ];
        check_assert_eq!(completed_tail_step(&events, &plan), None);
    }
    Ok(())
}
