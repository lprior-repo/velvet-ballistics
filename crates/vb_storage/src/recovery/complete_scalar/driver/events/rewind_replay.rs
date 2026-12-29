use super::{
    Driver, E, EventSeq, RecoveryError, TestResult, TraceReplayInput, TraceReplayMode, accepted,
    admission, replay_driver,
};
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
fn timeout<'a>(
    plan: &'a CompiledWorkflow,
    points: &'a [RetryRewindPoint],
) -> TestResult<(Driver<'a>, RetryRewindPoint)> {
    let input = TraceReplayInput {
        initial_inputs: &[],
        store_checkpoint: None,
        rewind_points: points,
        mode: TraceReplayMode::Scalar,
    };
    let mut d = replay_driver(plan, &input, points, RUN)?;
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
    let (mut d, p) = timeout(&plan, &[])?;
    d.apply_bound_event(&E::RunFailedEvent {
        run: RUN,
        seq: EventSeq::new(8),
        attempt: 1,
    })?;
    d.apply_bound_event(&checkpoint())?;
    check_condition!(
        matches!(d.clone().apply_bound_event(&start(10,2)),Err(RecoveryError::ReplayDivergence{detail,..}) if detail=="retry checkpoint state missing")
    );
    d.grant_checkpoint(&p)?;
    check_assert_eq!(d.attempt.phase, Phase::Granted);
    check_assert_eq!(d.frame.checkpoint_v1(), p.frame);
    d.apply_bound_event(&start(10, 2))?;
    check_assert_eq!(d.run_attempt(), 2);
    Ok(())
}

fn apply(d: &mut Driver<'_>, p: &RetryRewindPoint, code: u8) -> TestResult<&'static str> {
    let mut point = p.clone();
    let result = match code {
        b'F' => d.apply_bound_event(&E::RunFailedEvent {
            run: RUN,
            seq: EventSeq::new(8),
            attempt: 1,
        }),
        b'C' | b'P' => d.apply_bound_event(&checkpoint()),
        b'S' | b'R' | b'J' => d.apply_bound_event(&start(
            if d.previous_seq == Some(8) { 9 } else { 10 },
            match code {
                b'R' => 1,
                b'J' => 3,
                _ => 2,
            },
        )),
        _ => {
            match code {
                b'G' => {}
                b'A' => point.attempt = 3,
                b'W' => point.step = StepIdx::ZERO,
                b'E' => {
                    point.frame.executed = point
                        .frame
                        .executed
                        .checked_add(1)
                        .ok_or("rewind execution count overflow")?
                }
                b'V' => point.store.symbols.push("foreign".into()),
                b'L' => {
                    *point
                        .action_attempts
                        .first_mut()
                        .ok_or("missing first action attempt")? = 1
                }
                _ => return Err("unknown rewind probe".into()),
            }
            d.grant_checkpoint(&point)
        }
    };
    verdict(result)
}
fn verdict(result: crate::recovery::RecoveryResult<()>) -> TestResult<&'static str> {
    match result {
        Ok(()) => Ok("Ok"),
        Err(RecoveryError::ReplayDivergence { step, detail }) if step == ASK => {
            match detail.as_str() {
                "retry checkpoint differs from the replayed run" => Ok("Mismatch"),
                "no retry checkpoint to grant" => Ok("Absent"),
                "retry checkpoint state missing" => Ok("Missing"),
                "step start lacks run attempt authority" => Ok("Authority"),
                _ => Err(detail.into()),
            }
        }
        Err(e) => Err(e.into()),
    }
}
fn phase(d: &Driver<'_>) -> &'static str {
    match d.attempt.phase {
        Phase::Failed if d.unproven_checkpoint == Some((2, ASK)) => "Pending",
        Phase::Failed => "Failed",
        Phase::Granted => "Granted",
        Phase::Open => "Running",
    }
}

fn replay_cut(plan: &CompiledWorkflow, path: &str) -> TestResult<String> {
    let (_, promise) = timeout(plan, &[])?;
    let points = if path.starts_with("FP") {
        std::slice::from_ref(&promise)
    } else {
        &[]
    };
    let (mut d, p) = timeout(plan, points)?;
    let mut status = "Ok";
    for code in path.bytes() {
        check_assert_eq!(status, "Ok", "continued after rejection: {path}");
        status = apply(&mut d, &p, code)?;
    }
    let state = phase(&d);
    let frame = d.frame.checkpoint_v1();
    if state == "Granted" {
        check_assert_eq!(frame, p.frame);
        check_condition!(d.expired_ask.is_none());
    }
    check_assert_eq!(d.terminal, matches!(state, "Failed" | "Pending"));
    check_condition!(d.rewind_points.is_empty());
    let attempt = d.run_attempt();
    let charge = frame
        .executed
        .checked_sub(p.frame.executed)
        .ok_or("lost prefix charge")?;
    Ok(format!("{path}|{state}|{attempt}|{charge}|{status}"))
}

#[test]
fn scalar_rewind_replays_each_tlc_cut() -> TestResult {
    let plan = plan()?;
    let mut paths = std::collections::BTreeSet::new();
    for row in include_str!("rewind.rows").lines() {
        let (path, _) = row.split_once('|').ok_or("invalid rewind row")?;
        check_condition!(paths.insert(path));
        check_assert_eq!(replay_cut(&plan, path)?, row);
    }
    check_assert_eq!(paths.len(), 20);
    Ok(())
}
