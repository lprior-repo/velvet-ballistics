//! Check image restoration, not the already verified `pause::may_store` predicate.
use super::*;
use crate::test_assertions::TestResult;
use vb_core::frame::CheckpointStepState as Mark;
use vb_core::workflow::{ResourceContract, WorkflowParts, node};
use vb_core::{ActionId, ActionTicket, ConstIdx, ConstValue, Deadline, SeqNo, WorkflowDigest};
const STEP: StepIdx = StepIdx::new(1);
const RUN: RunId = RunId::new(27);
const OUT: SlotIdx = SlotIdx::new(1);
const INPUT: SlotIdx = SlotIdx::ZERO;
const ACTION: ActionId = ActionId::new(4);

fn plan(kind: &str) -> TestResult<CompiledWorkflow> {
    let mut nodes = vec![node(
        StepIdx::ZERO,
        K::SetConst {
            value: ConstIdx::new(0),
        },
        Some(INPUT),
        Some(STEP),
    )];
    let next = StepIdx::new(2);
    let end = if kind == "Question" {
        StepIdx::new(3)
    } else {
        next
    };
    let (op, out) = match kind {
        "Action" | "Retry" => (
            K::Do {
                action: ACTION,
                input: INPUT,
            },
            Some(OUT),
        ),
        "Question" => (
            K::Ask {
                prompt: INPUT,
                timeout_slot: Deadline::Unset,
            },
            Some(OUT),
        ),
        "Event" => (
            K::WaitEvent {
                event: INPUT,
                timeout_slot: Deadline::Unset,
            },
            None,
        ),
        "Wait" | "Idle" => (
            K::WaitUntil {
                deadline_slot: INPUT,
            },
            None,
        ),
        _ => return Err(kind.to_string().into()),
    };
    nodes.push(node(STEP, op, out, Some(next)));
    if kind == "Question" {
        nodes.push(node(
            next,
            K::AskResume { answer: OUT },
            Some(SlotIdx::new(2)),
            Some(end),
        ));
    }
    nodes.push(node(end, K::Finish { result: INPUT }, None, None));
    Ok(CompiledWorkflow::try_from_parts(WorkflowParts {
        semantic_source_identity: None,
        source_metadata: None,
        name: "image".into(),
        input_slots: Box::new([]),
        digest: WorkflowDigest::from_bytes([12; 32]),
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

fn scheduled() -> ScheduledAction {
    ScheduledAction {
        ticket: ActionTicket {
            run: RUN,
            step: STEP,
            seq: SeqNo::ZERO,
            action: ACTION,
            run_attempt: 1,
            attempt: 1,
            idempotency_key: vb_core::action::compute_action_idempotency_key(
                RUN,
                1,
                SeqNo::ZERO,
                ACTION,
            ),
            capacity: 1,
            fencing_token: 7,
        },
        input: INPUT,
        output: OUT,
        abi_digest: WorkflowDigest::from_bytes([7; 32]),
    }
}

fn seed(plan: &CompiledWorkflow, kind: &str) -> TestResult<(ReplayImage, u64)> {
    let mut replay = RunReplay::new(plan, &[], None, RUN)?;
    check_condition!(replay.image().is_none());
    replay.0.started = true;
    replay.0.previous_seq = Some(17);
    replay.0.settled_retry_fence = Some(6);
    let mut image = replay.image().ok_or("missing initial image")?;
    image.frame.pc = STEP;
    let (mark, wait) = match kind {
        "Idle" => (Mark::Pending, WaitsFor::Nothing),
        "Action" => (Mark::Running, WaitsFor::Action(scheduled())),
        "Retry" => (
            Mark::Waiting,
            WaitsFor::RetryTimer {
                failed: scheduled(),
                delay_ms: 101,
            },
        ),
        "Wait" => (
            Mark::Waiting,
            WaitsFor::Wait {
                step: STEP,
                attempt: 3,
            },
        ),
        "Event" => (Mark::Waiting, WaitsFor::Event(STEP)),
        "Question" => (Mark::Asking, WaitsFor::Question(STEP)),
        _ => return Err(kind.to_string().into()),
    };
    image.waits_for = wait;
    *image.frame.states.get_mut(1).ok_or("missing step")? = mark;
    *image.action_attempts.get_mut(1).ok_or("missing attempts")? = 2;
    *image.action_calls.get_mut(1).ok_or("missing calls")? = 9;
    Ok((image, replay.0.max_total_steps))
}

fn vary(image: &mut ReplayImage, fault: &str, limit: u64) -> TestResult {
    let frame = &mut image.frame;
    match fault {
        "Exact" => {}
        "Limit" => frame.executed = limit,
        "Over" => frame.executed = limit.checked_add(1).ok_or("unbounded plan")?,
        "Run" => frame.run_id = RunId::new(28),
        "States" => frame.states.push(Mark::Pending),
        "Calls" => image.action_calls = Box::new([]),
        "Attempts" => image.action_attempts = Box::new([]),
        "Slots" => {
            frame.slots.push(None);
            frame.taint.push(Taint::Clean);
        }
        "Capacity" => frame.max_parallel_in_flight ^= 1,
        "Zero" => image.run_attempt = 0,
        "Taint" => frame.taint.push(Taint::Clean),
        "Outside" => frame.pc = StepIdx::new(u16::MAX),
        "Lanes" => {
            frame.parallel_in_flight = frame
                .max_parallel_in_flight
                .checked_add(1)
                .ok_or("unbounded lanes")?
        }
        "EmptySecret" => *frame.taint.first_mut().ok_or("no cell")? = Taint::Secret,
        "Pc" => frame.pc = StepIdx::ZERO,
        "Mark" => *frame.states.get_mut(1).ok_or("no step")? = Mark::Succeeded,
        "Node" => {
            frame.pc = StepIdx::ZERO;
            frame.states.swap(0, 1);
            match &mut image.waits_for {
                WaitsFor::Action(a) | WaitsFor::RetryTimer { failed: a, .. } => {
                    a.ticket.step = StepIdx::ZERO
                }
                WaitsFor::Event(step) | WaitsFor::Question(step) | WaitsFor::Wait { step, .. } => {
                    *step = StepIdx::ZERO
                }
                WaitsFor::Nothing => return Err("idle has no suspension".into()),
            }
        }
        _ => {
            let (WaitsFor::Action(a) | WaitsFor::RetryTimer { failed: a, .. }) =
                &mut image.waits_for
            else {
                return Err("ticket fault without ticket".into());
            };
            match fault {
                "Owner" => a.ticket.run = RunId::new(28),
                "Identity" => a.ticket.action = ActionId::new(5),
                "Input" => a.input = OUT,
                "Output" => a.output = INPUT,
                _ => return Err(fault.to_string().into()),
            }
        }
    }
    Ok(())
}

fn replay(kind: &str, fault: &str, verdict: &str) -> TestResult {
    let plan = plan(kind)?;
    let (mut image, limit) = seed(&plan, kind)?;
    vary(&mut image, fault, limit)?;
    let result = RunReplay::from_image(&plan, image.clone());
    if verdict == "Refuse" {
        let Err(crate::recovery::RecoveryError::ReplayDivergence { step, detail }) = result else {
            return Err("expected replay divergence".into());
        };
        check_assert_eq!(step, plan.entry());
        check_assert_eq!(
            detail,
            if kind == "Question" && fault == "Node" {
                "Ask resume authority missing"
            } else {
                "stored replay does not fit the plan"
            }
        );
        return Ok(());
    }
    check_assert_eq!(verdict, "Restore");
    let restored = result?;
    let d = &restored.0;
    check_condition!(
        d.accepted && d.admitted && d.started && d.admission_prefix_closed && d.origin_seen
    );
    check_assert_eq!(restored.image().as_ref(), Some(&image));
    check_condition!(!restored.ends_undecided());
    for seq in [17, 18] {
        let mut tail = restored.clone();
        let admission = E::RunAccepted {
            run: RUN,
            seq: crate::EventSeq::new(seq),
            workflow: plan.digest(),
        };
        if kind == "Retry" {
            // Retry resolution buffers one row. It cannot be stored or finished.
            tail.push(&admission)?;
            check_condition!(tail.ends_undecided() && tail.image().is_none());
            check_assert_eq!(tail.0.previous_seq, Some(17));
            check_condition!(
                matches!(tail.finish(),Err(crate::recovery::RecoveryError::ReplayDivergence{step,detail}) if step==STEP && detail=="incomplete delayed retry resolution")
            );
        } else {
            check_condition!(tail.push(&admission).is_err());
        }
    }
    Ok(())
}

#[test]
fn replay_image_model_replays_tlc_seeds() -> TestResult {
    let mut seen = std::collections::BTreeSet::new();
    for line in include_str!("../../../../tests/fixtures/replay_image.txt").lines() {
        let fields = line.split('|').collect::<Vec<_>>();
        let [kind, fault, verdict] = fields.as_slice() else {
            return Err(line.into());
        };
        check_condition!(seen.insert((*kind, *fault)));
        replay(kind, fault, verdict).map_err(|e| format!("{line}: {e}"))?;
    }
    check_assert_eq!(seen.len(), 107);
    Ok(())
}
