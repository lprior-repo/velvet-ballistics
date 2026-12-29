use super::*;
use crate::test_assertions::TestResult;
use crate::{EventSeq, inputs::compute_input_digest};
use vb_core::{AggregateResourceBudget, CapabilitySet, RunId, RuntimePolicy, workflow::node};

fn plan(timed: bool) -> TestResult<CompiledWorkflow> {
    let mut parts = crate::recovery::tests::deterministic_plan()?.to_parts();
    let zero = SlotIdx::ZERO;
    let next = StepIdx::new(1);
    let mut nodes = vec![
        node(
            StepIdx::ZERO,
            K::SetConst {
                value: vb_core::ConstIdx::new(0),
            },
            Some(zero),
            Some(next),
        ),
        node(
            next,
            K::WaitUntil {
                deadline_slot: zero,
            },
            None,
            Some(StepIdx::new(2)),
        ),
    ];
    if timed {
        nodes.push(node(
            StepIdx::new(2),
            K::Ask {
                prompt: zero,
                timeout_slot: Some(zero).into(),
            },
            Some(SlotIdx::new(1)),
            Some(StepIdx::new(3)),
        ));
        parts.slot_count = 3;
        nodes.push(node(
            StepIdx::new(3),
            K::AskResume {
                answer: SlotIdx::new(1),
            },
            Some(SlotIdx::new(2)),
            Some(StepIdx::new(4)),
        ));
    }
    nodes.push(node(
        StepIdx::new(if timed { 4 } else { 2 }),
        K::Finish { result: zero },
        None,
        None,
    ));
    parts.nodes = nodes.into();
    Ok(CompiledWorkflow::try_from_parts(parts)?)
}

#[test]
fn wait_receipt_and_success_cut_obey_attempt_policy() -> TestResult {
    let run = RunId::new(716);
    for timed in [false, true] {
        let plan = plan(timed)?;
        let seq = EventSeq::new;
        let mut rows = vec![
            E::RunAccepted {
                run,
                seq: seq(0),
                workflow: plan.digest(),
            },
            E::RunAdmissionBudget {
                run,
                seq: seq(1),
                artifact_digest: plan.digest(),
                input_digest: RunInputBinding::Digest(compute_input_digest(&[])?),
                policy_pin: RunPolicyPin::Pinned(plan.digest()),
                granted_capabilities: CapabilitySet::empty(),
                policy: RuntimePolicy::Strict,
                budget: AggregateResourceBudget::from_workflow(&plan)?,
            },
            E::StepStarted {
                run,
                seq: seq(2),
                step: plan.entry(),
                attempt: 1,
            },
        ];
        let need = if timed {
            ReplayNeed::CountOnly
        } else {
            ReplayNeed::Required
        };
        check_assert_eq!(replay_need(&rows, &plan, &[])?, ReplayNeed::None);
        rows.push(E::StepSucceeded {
            run,
            seq: seq(3),
            step: plan.entry(),
            output: SlotIdx::ZERO,
        });
        check_condition!(!has_replayable_wait(&rows, &plan));
        check_assert_eq!(replay_need(&rows, &plan, &[])?, need);
        rows.push(E::StepStarted {
            run,
            seq: seq(4),
            step: StepIdx::new(1),
            attempt: 1,
        });
        check_condition!(has_replayable_wait(&rows, &plan));
        check_assert_eq!(replay_need(&rows, &plan, &[])?, need);
        rows.push(E::RunCancelled {
            run,
            seq: seq(5),
            attempt: 1,
            reason: None,
        });
        check_condition!(!has_replayable_wait(&rows, &plan));
        check_assert_eq!(replay_need(&rows, &plan, &[])?, ReplayNeed::None);
        rows.pop();
        rows.pop();
        rows.push(E::StepStarted {
            run,
            seq: seq(4),
            step: StepIdx::new(1),
            attempt: 2,
        });
        let later = replay_need(&rows, &plan, &[]);
        if timed {
            check_assert_eq!(later?, ReplayNeed::None);
        } else {
            check_condition!(
                matches!(later, Err(RecoveryError::ReplayDivergence { detail, .. }) if detail == "unproven bound run attempt")
            );
        }
    }
    Ok(())
}
