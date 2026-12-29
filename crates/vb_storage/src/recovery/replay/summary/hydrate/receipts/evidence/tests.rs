use super::*;
use crate::test_assertions::TestResult;
use vb_core::workflow::{ResourceContract, WorkflowParts, node};
use vb_core::{ConstIdx, ConstValue, RunId, SlotIdx, SlotValue, Taint, WorkflowDigest};
const INPUT: SlotIdx = SlotIdx::ZERO;
const ANSWER: SlotIdx = SlotIdx::new(1);
const ASK: StepIdx = StepIdx::new(2);

fn plan(deadline: Deadline) -> TestResult<CompiledWorkflow> {
    let s = StepIdx::new;
    let nodes = Box::new([
        node(
            s(0),
            K::SetConst {
                value: ConstIdx::new(0),
            },
            Some(INPUT),
            Some(s(1)),
        ),
        node(
            s(1),
            K::WaitEvent {
                event: INPUT,
                timeout_slot: deadline,
            },
            None,
            Some(ASK),
        ),
        node(
            ASK,
            K::Ask {
                prompt: INPUT,
                timeout_slot: deadline,
            },
            Some(ANSWER),
            Some(s(3)),
        ),
        node(
            s(3),
            K::AskResume { answer: ANSWER },
            Some(SlotIdx::new(2)),
            Some(s(4)),
        ),
        node(
            s(4),
            K::WaitUntil {
                deadline_slot: INPUT,
            },
            None,
            Some(s(5)),
        ),
        node(
            s(5),
            K::Finish {
                result: SlotIdx::new(2),
            },
            None,
            None,
        ),
    ]);
    Ok(CompiledWorkflow::try_from_parts(WorkflowParts {
        semantic_source_identity: None,
        source_metadata: None,
        name: "receipts".into(),
        input_slots: Box::new([]),
        digest: WorkflowDigest::from_bytes([0; 32]),
        nodes,
        expressions: Box::new([]),
        accessors: Box::new([]),
        constants: Box::new([ConstValue::I64(1)]),
        slot_count: 3,
        symbols_count: 0,
        entry: s(0),
        resource_contract: ResourceContract::DEFAULT,
        step_names: Box::new([]),
    })?)
}

#[test]
fn deadline_kind_and_wait_until_are_distinct() -> TestResult {
    for (deadline, timed) in [(Deadline::Unset, false), (Deadline::Slot(INPUT), true)] {
        let workflow = plan(deadline)?;
        for i in 0..=6 {
            let s = StepIdx::new(i);
            check_assert_eq!(is_timed_wait(&workflow, s), i == 4 || (i == 1 && timed));
            check_assert_eq!(is_timed_ask(&workflow, s), i == 2 && timed);
        }
    }
    Ok(())
}

#[test]
fn answer_requires_both_neighbors_and_preserves_taint() -> TestResult {
    let workflow = plan(Deadline::Unset)?;
    let run = RunId::new(7);
    let q = EventSeq::new;
    let value = SlotValue::I64(71);
    let extra = crate::slot_extra::encode_slot_written_extra(Taint::Secret, None)
        .map_err(|e| format!("{e:?}"))?;
    let bytes = postcard::to_allocvec(&value)?;
    let write = |seq, slot, attempt| E::SlotWrittenEvent {
        run,
        seq: q(seq),
        slot,
        attempt,
        value: Some(bytes.clone()),
        extra: Some(extra.clone()),
    };
    let done = |seq, step, output| E::StepSucceeded {
        run,
        seq: q(seq),
        step,
        output,
    };
    let good = write(8, ANSWER, 1);
    let success = done(10, ASK, ANSWER);
    let receipt = |prev: &E, next: &E| answer_receipt(&workflow, ASK, q(9), Some(prev), Some(next));
    let Some(Receipt::Answer(entry)) = receipt(&good, &success) else {
        return Err("valid answer rejected".into());
    };
    check_assert_eq!(
        (entry.slot, entry.value, entry.taint),
        (ANSWER, value, Taint::Secret)
    );
    for bad in [write(7, ANSWER, 1), write(8, INPUT, 1), write(8, ANSWER, 2)] {
        check_condition!(receipt(&bad, &success).is_none());
    }
    for bad in [
        done(11, ASK, ANSWER),
        done(10, ASK, INPUT),
        done(10, StepIdx::ZERO, ANSWER),
    ] {
        check_condition!(receipt(&good, &bad).is_none());
    }
    Ok(())
}
