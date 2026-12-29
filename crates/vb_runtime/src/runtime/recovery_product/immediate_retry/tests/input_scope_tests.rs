use super::tests::{immediate_retry_workflow, ticket};
use super::{FailedAction, decision_kernel::Decision, remaining_immediate_retry};
use vb_core::{ActionId, CompiledWorkflow, StepIdx};

fn failure(attempt: u16, capacity: u16) -> FailedAction {
    let mut ticket = ticket(attempt);
    ticket.capacity = capacity;
    FailedAction {
        run: ticket.run,
        step: ticket.step,
        action: ticket.action,
        ticket: Some(ticket),
        decision: Decision::Open,
    }
}

#[test]
fn remaining_retry_preserves_ticket_and_checks_capacity_before_exhaustion()
-> proptest::test_runner::TestCaseResult {
    let plan = immediate_retry_workflow()?;
    for attempt in [0, 1, 2, 3, u16::MAX] {
        let failed = failure(attempt, 2);
        let expected = if attempt == 1 { failed.ticket } else { None };
        proptest::prop_assert_eq!(remaining_immediate_retry(&failed, &plan)?, expected);
        for capacity in [0, 1, 3, u16::MAX] {
            let wrong = failure(attempt, capacity);
            proptest::prop_assert_eq!(
                remaining_immediate_retry(&wrong, &plan),
                Err(crate::RuntimeError::RecoveryCannotResume {
                    reason: "pending_action_capacity_mismatch".into(),
                })
            );
        }
    }
    Ok(())
}

#[test]
fn unrelated_retry_inputs_never_raise_a_capacity_error() -> proptest::test_runner::TestCaseResult {
    let plan = immediate_retry_workflow()?;
    let mut wrong = failure(1, 3);
    wrong.action = ActionId::new(9);
    proptest::prop_assert_eq!(remaining_immediate_retry(&wrong, &plan)?, None);
    for step in [StepIdx::new(1), StepIdx::new(u16::MAX)] {
        let mut absent = failure(1, 3);
        absent.step = step;
        proptest::prop_assert_eq!(remaining_immediate_retry(&absent, &plan)?, None);
    }
    let mut absent = failure(1, 3);
    absent.ticket = None;
    proptest::prop_assert_eq!(remaining_immediate_retry(&absent, &plan)?, None);
    let mut parts = plan.to_parts();
    let policy = parts
        .nodes
        .first_mut()
        .and_then(|node| node.retry.as_mut())
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("missing retry policy"))?;
    policy.delay_ms = 1;
    let delayed = CompiledWorkflow::try_from_parts(parts)?;
    proptest::prop_assert_eq!(remaining_immediate_retry(&failure(1, 3), &delayed)?, None);
    Ok(())
}

#[test]
fn immediate_retry_preserves_full_delay_and_attempt_widths() {
    use super::input_scope::{Remaining, immediate_left};
    use vb_core::action::retry::can_advance;

    let limit = u16::MAX;
    let advances = can_advance(65_534, limit);
    assert!(matches!(
        immediate_left(0, Some(65_534), 65_534, limit, limit, advances),
        Remaining::Retry
    ));
    // The low 32 bits are zero, but the policy is not immediate.
    assert!(matches!(
        immediate_left(1_u64 << 32, Some(65_535), 65_535, limit, limit, advances),
        Remaining::None
    ));
}
