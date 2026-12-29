use super::*;
use crate::recovery::{readers::RowReader, tests::shape_validation_seed};
use vb_core::{
    SlotIdx,
    workflow::{ResourceContract, WorkflowParts, node},
};
use vb_storage::{EventSeq, JournalEvent as E};
fn plan(kind: CompiledNodeKind) -> Result<CompiledWorkflow, String> {
    let next = StepIdx::new(1);
    CompiledWorkflow::try_from_parts(WorkflowParts {
        semantic_source_identity: None,
        source_metadata: None,
        name: "suspension".into(),
        digest: vb_core::WorkflowDigest::from_bytes([7; 32]),
        nodes: Box::from([
            node(StepIdx::ZERO, kind, None, Some(next)),
            node(
                next,
                CompiledNodeKind::Finish {
                    result: SlotIdx::ZERO,
                },
                None,
                None,
            ),
        ]),
        expressions: Box::from([]),
        accessors: Box::from([]),
        constants: Box::from([]),
        slot_count: 2,
        symbols_count: 0,
        entry: StepIdx::ZERO,
        step_names: Box::from([]),
        input_slots: Box::from([SlotIdx::ZERO, SlotIdx::new(1)].map(|slot| {
            vb_core::CompiledInputSlot {
                slot,
                kind: vb_core::InputSlotKind::Any,
                constraint: vb_core::CompiledInputConstraint::required(),
            }
        })),
        resource_contract: ResourceContract::DEFAULT,
    })
    .map_err(|e| format!("{e:?}"))
}
fn event(timeout: Option<SlotIdx>) -> Result<CompiledWorkflow, String> {
    plan(CompiledNodeKind::WaitEvent {
        event: SlotIdx::ZERO,
        timeout_slot: timeout.into(),
    })
}
#[test]
fn suspension_controls() -> crate::test_assertions::TestResult {
    let mut seed = shape_validation_seed();
    let run = seed.summary.run;
    let step = seed.pc;
    let mut rows = SuspensionRows::default();
    let open = event(None)?;
    let timed = event(Some(SlotIdx::new(1)))?;
    check_assert_eq!(
        recoverable_open_wait_event_boundary(&seed, &open, &rows),
        None
    );
    rows.push(&E::StepStarted {
        run,
        step,
        seq: EventSeq::new(0),
        attempt: 1,
    });
    for (state, eligible) in [
        (RecoveredStepState::Running, true),
        (RecoveredStepState::Asking, false),
        (RecoveredStepState::Waiting, true),
    ] {
        seed.steps.first_mut().ok_or("missing entry")?.state = state;
        check_assert_eq!(
            recoverable_open_wait_event_boundary(&seed, &open, &rows),
            eligible.then_some(RecoveredOpenWaitEvent::new(step))
        );
        check_assert_eq!(
            recoverable_open_wait_event_boundary(&seed, &timed, &rows),
            None
        );
    }
    check_assert_eq!(recoverable_waiting_timer(&seed, &timed, step, &rows), None);
    let seq = EventSeq::new(1);
    rows.push(&E::WaitScheduledEvent {
        run,
        step,
        seq,
        attempt: 1,
    });
    check_assert_eq!(
        recoverable_open_wait_event_boundary(&seed, &open, &rows),
        None
    );
    check_assert_eq!(recoverable_waiting_timer(&seed, &open, step, &rows), None);
    let until = plan(CompiledNodeKind::WaitUntil {
        deadline_slot: SlotIdx::ZERO,
    })?;
    for workflow in [&timed, &until] {
        for (first, last, valid) in [
            (0, 1, true),
            (1, 2, true),
            (1, 1, true),
            (2, 1, false),
            (0, 0, false),
            (2, 3, false),
        ] {
            seed.summary.first_seq = EventSeq::new(first);
            seed.summary.last_seq = EventSeq::new(last);
            check_assert_eq!(
                recoverable_waiting_timer(&seed, workflow, step, &rows),
                valid.then_some(RecoveredTimerSuspension::new(step, seq, None))
            );
        }
    }
    seed.summary.first_seq = EventSeq::new(0);
    seed.summary.last_seq = EventSeq::new(u64::MAX);
    check_condition!(seq_in_seed_range(&seed, seed.summary.last_seq));
    seed.pc = StepIdx::new(1);
    check_assert_eq!(recoverable_waiting_timer(&seed, &timed, step, &rows), None);
    Ok(())
}
