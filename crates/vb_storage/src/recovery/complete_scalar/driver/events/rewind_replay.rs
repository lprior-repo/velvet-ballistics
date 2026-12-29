use super::{Driver, E, EventSeq, RecoveryError, TestResult, accepted, admission, driver};
use crate::recovery::complete_scalar::RetryRewindPoint;
use crate::recovery::run_attempt_kernel::Phase;
use vb_core::value::ConstValue;
use vb_core::workflow::{ResourceContract, WorkflowParts, node};
use vb_core::{CompiledNodeKind as K, CompiledWorkflow, RunId, SlotIdx, StepIdx, WorkflowDigest};
const RUN: RunId = RunId::new(820);
const ASK: StepIdx = StepIdx::new(1);
fn plan() -> TestResult<CompiledWorkflow> {
    let s = SlotIdx::new;
    let nodes = vec![
        node(
            StepIdx::ZERO,
            K::SetConst {
                value: vb_core::ConstIdx::new(0),
            },
            Some(s(0)),
            Some(ASK),
        ),
        node(
            ASK,
            K::Ask {
                prompt: s(0),
                timeout_slot: Some(s(0)).into(),
            },
            Some(s(1)),
            Some(StepIdx::new(2)),
        ),
        node(
            StepIdx::new(2),
            K::AskResume { answer: s(1) },
            Some(s(2)),
            Some(StepIdx::new(3)),
        ),
        node(StepIdx::new(3), K::Finish { result: s(2) }, None, None),
    ];
    Ok(CompiledWorkflow::try_from_parts(WorkflowParts {
        semantic_source_identity: None,
        source_metadata: None,
        name: "rewind".into(),
        input_slots: Box::new([]),
        digest: WorkflowDigest::from_bytes([5; 32]),
        nodes: nodes.into(),
        expressions: Box::new([]),
        accessors: Box::new([]),
        constants: vec![ConstValue::I64(42)].into(),
        slot_count: 3,
        symbols_count: 0,
        entry: StepIdx::ZERO,
        resource_contract: ResourceContract::DEFAULT,
        step_names: Box::new([]),
    })?)
}
fn start(seq: u64, attempt: u16) -> E {
    E::StepStarted {
        run: RUN,
        seq: EventSeq::new(seq),
        step: ASK,
        attempt,
    }
}
// The promise comes from BEFORE the Ask, not from the rewind implementation.
fn timeout(plan: &CompiledWorkflow) -> TestResult<(Driver<'_>, RetryRewindPoint)> {
    let mut d = driver(plan, RUN)?;
    let run = RUN;
    let seq = EventSeq::new;
    let step = StepIdx::ZERO;
    for row in [
        accepted(plan, run),
        admission(plan, run)?,
        E::StepStarted {
            run,
            seq: seq(2),
            step,
            attempt: 1,
        },
        E::SlotWrittenEvent {
            run,
            seq: seq(3),
            slot: SlotIdx::new(0),
            attempt: 1,
            value: Some(postcard::to_allocvec(&vb_core::SlotValue::I64(42))?),
            extra: Some(
                crate::slot_extra::encode_slot_written_extra(vb_core::value::Taint::Clean, None)
                    .map_err(|_| "taint")?,
            ),
        },
        E::StepSucceeded {
            run,
            seq: seq(4),
            step,
            output: SlotIdx::new(0),
        },
    ] {
        d.apply_bound_event(&row)?;
    }
    let step = ASK;
    let point = RetryRewindPoint {
        attempt: 2,
        step,
        frame: d.frame.checkpoint_v1(),
        store: d.store.checkpoint_v1(),
        action_attempts: vec![0; 4].into(),
    };
    for row in [
        start(5, 1),
        E::AskScheduledEvent {
            run,
            seq: seq(6),
            step,
            attempt: 1,
        },
        E::AskTimedOutEvent {
            run,
            seq: seq(7),
            step,
            attempt: 1,
        },
    ] {
        d.apply_bound_event(&row)?;
    }
    Ok((d, point))
}
fn checkpoint() -> E {
    E::RetryCheckpoint {
        run: RUN,
        seq: EventSeq::new(9),
        attempt: 2,
        step: ASK,
        payload_digest: [0; 32],
        payload: vec![],
    }
}
#[test]
fn scalar_rewind_at_timeout_cut() -> TestResult {
    let plan = plan()?;
    let (mut d, p) = timeout(&plan)?;
    d.apply_bound_event(&E::RunFailedEvent {
        run: RUN,
        seq: EventSeq::new(8),
        attempt: 1,
    })?;
    d.apply_bound_event(&checkpoint())?;
    assert!(
        matches!(d.clone().apply_bound_event(&start(10,2)),Err(RecoveryError::ReplayDivergence{detail,..}) if detail=="retry checkpoint state missing")
    );
    d.grant_checkpoint(&p)?;
    assert_eq!(d.attempt.phase, Phase::Granted);
    assert_eq!(d.frame.checkpoint_v1(), p.frame);
    d.apply_bound_event(&start(10, 2))?;
    assert_eq!(d.run_attempt(), 2);
    Ok(())
}
