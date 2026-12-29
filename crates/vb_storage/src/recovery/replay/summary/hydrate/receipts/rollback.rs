//! Replay each nonempty TLC cut from scratch. A later visit can revoke a receipt,
//! so extending the previous cut's already-pruned accumulator would be unsound.
use super::{E, EventSeq, FrameSeedAccumulator, K, Receipt, SuspensionReceipts};
use crate::test_assertions::TestResult;
use vb_core::workflow::{
    CompiledWorkflow, ResourceContract, WorkflowParts, node, node_with_handler,
};
use vb_core::{
    ConstIdx, ConstValue, Deadline, RunId, SlotIdx, SlotValue, StepIdx, Taint, WorkflowDigest,
};

const RUN: RunId = RunId::new(175);
const STEP: StepIdx = StepIdx::new(1);
const HANDLER: StepIdx = StepIdx::new(2);
const END: StepIdx = StepIdx::new(3);
const ERROR: SlotIdx = SlotIdx::new(1);

fn workflow(ask: bool) -> TestResult<CompiledWorkflow> {
    let value = SlotIdx::ZERO;
    let answer = SlotIdx::new(2);
    let (suspend, resume) = if ask {
        (
            node(
                STEP,
                K::Ask {
                    prompt: value,
                    timeout_slot: Deadline::Slot(value),
                },
                Some(answer),
                Some(HANDLER),
            ),
            node(
                HANDLER,
                K::AskResume { answer },
                Some(SlotIdx::new(3)),
                Some(END),
            ),
        )
    } else {
        (
            node_with_handler(
                STEP,
                K::WaitUntil {
                    deadline_slot: value,
                },
                None,
                Some(END),
                HANDLER,
                Some(ERROR),
            ),
            node(
                HANDLER,
                K::Copy { source: ERROR },
                Some(SlotIdx::new(3)),
                Some(END),
            ),
        )
    };
    let first = node(
        StepIdx::ZERO,
        K::SetConst {
            value: ConstIdx::new(0),
        },
        Some(value),
        Some(STEP),
    );
    let finish = node(END, K::Finish { result: value }, None, None);
    Ok(CompiledWorkflow::try_from_parts(WorkflowParts {
        semantic_source_identity: None,
        source_metadata: None,
        name: "receipt_rollback".into(),
        input_slots: Box::new([]),
        digest: WorkflowDigest::from_bytes([45; 32]),
        nodes: vec![first, suspend, resume, finish].into(),
        expressions: Box::new([]),
        accessors: Box::new([]),
        constants: vec![ConstValue::I64(42)].into(),
        slot_count: 4,
        symbols_count: 0,
        entry: StepIdx::ZERO,
        resource_contract: ResourceContract::DEFAULT,
        step_names: Box::new([]),
    })?)
}

fn capture(seq: EventSeq) -> TestResult<E> {
    Ok(E::SlotWrittenEvent {
        run: RUN,
        seq,
        slot: ERROR,
        attempt: 1,
        value: Some(postcard::to_allocvec(&SlotValue::I64(i64::try_from(
            seq.get(),
        )?))?),
        extra: Some(
            crate::slot_extra::encode_slot_written_extra(Taint::Secret, None)
                .map_err(|error| format!("capture: {error:?}"))?,
        ),
    })
}

fn row(ask: bool, code: u8, seq: EventSeq) -> TestResult<E> {
    let run = RUN;
    let step = STEP;
    let attempt = 1;
    Ok(match code {
        b'C' => capture(seq)?,
        b'S' => E::StepStarted {
            run,
            seq,
            step,
            attempt,
        },
        b'H' => E::StepStarted {
            run,
            seq,
            step: HANDLER,
            attempt,
        },
        b'X' => E::StepStarted {
            run,
            seq,
            step: END,
            attempt,
        },
        b'F' => E::StepFailed {
            run,
            seq,
            step,
            attempt,
        },
        b'Q' if ask => E::AskScheduledEvent {
            run,
            seq,
            step,
            attempt,
        },
        b'Q' => E::WaitScheduledEvent {
            run,
            seq,
            step,
            attempt,
        },
        b'R' => E::WaitResolvedEvent {
            run,
            seq,
            step,
            attempt,
        },
        b'T' => E::AskTimedOutEvent {
            run,
            seq,
            step,
            attempt,
        },
        _ => return Err("unknown receipt row".into()),
    })
}

fn replay(plan: &CompiledWorkflow, path: &str) -> TestResult<String> {
    let mut events = Vec::new();
    for (i, code) in path.bytes().skip(1).enumerate() {
        events.push(row(
            path.starts_with('A'),
            code,
            EventSeq::new(
                u64::try_from(i)?
                    .checked_add(1)
                    .ok_or("receipt sequence overflow")?,
            ),
        )?);
    }
    let receipts = SuspensionReceipts::from_events(&events, plan);
    let mut seed = FrameSeedAccumulator::new(RUN, EventSeq::new(1), false);
    for event in &events {
        seed = seed.apply(event, Some(&receipts))?;
    }
    receipts.discard_captures_before_wait_failures(plan, &mut seed);
    let retained = match seed.slot_values.get(&ERROR) {
        Some(c) => {
            check_assert_eq!(c.entry.taint, Taint::Secret);
            check_assert_eq!(c.entry.value, SlotValue::I64(i64::try_from(c.at.get())?));
            c.at.get()
        }
        None => 0,
    };
    let mark = seed
        .step_states
        .get(&STEP)
        .map_or_else(|| "None".to_owned(), |s| format!("{s:?}"));
    let failure = match receipts.outcomes.get(&STEP) {
        Some(Receipt::WaitFailure { seq }) => seq.get(),
        _ => 0,
    };
    let timeout = receipts.ask_timeouts.get(&STEP).map_or(0, |seq| seq.get());
    Ok(format!("{path}|{retained}|{mark}|{failure}|{timeout}"))
}

#[test]
fn receipt_rollback_replays_every_tlc_cut() -> TestResult {
    let wait = workflow(false)?;
    let ask = workflow(true)?;
    let mut seen = std::collections::HashSet::new();
    for expected in include_str!("rollback.rows").lines() {
        let (path, _) = expected.split_once('|').ok_or("bad receipt cut")?;
        check_condition!(seen.insert(path), "duplicate {path}");
        let plan = match path.as_bytes().first() {
            Some(b'A') => &ask,
            Some(b'W') => &wait,
            _ => return Err("unknown receipt kind".into()),
        };
        check_assert_eq!(replay(plan, path)?, expected, "{path}");
    }
    check_assert_eq!(seen.len(), 31);
    Ok(())
}
