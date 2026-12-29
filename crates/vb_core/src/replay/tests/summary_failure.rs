use super::*;

#[test]
fn summary_failure_releases_abandoned_together_lanes() -> Fallible<()> {
    let plan = plan("Failure")?;
    let frame = crate::replay::ReplayEngine::new(&plan)
        .replay_frame_at_boundary_with_inputs(
            p(3),
            &mut ValueStore::default(),
            &[(s(0), SlotValue::I64(1), Taint::Clean)],
            |_| Some(crate::replay::ReplaySuspensionOutcome::ActionFailed { handler: p(3) }),
        )
        .map_err(|e| format!("summary: {e:?}"))?;
    check_assert_eq!(frame.parallel_in_flight(), 0);
    check_assert_eq!(frame.step_state(p(0))?, crate::StepState::Succeeded);
    check_assert_eq!(frame.step_state(p(1))?, crate::StepState::Failed);
    Ok(())
}

fn start(id: u16, entries: &[u16], join: u16, output: u16) -> CompiledNode {
    n(
        id,
        K::TogetherStart {
            branches: entries.iter().copied().map(p).collect(),
            join: p(join),
        },
        Some(output),
        None,
    )
}

fn join(id: u16, count: u16, slot: u16) -> Fallible<CompiledNode> {
    let next = id.checked_add(1).ok_or("join successor overflow")?;
    Ok(n(
        id,
        K::TogetherJoin {
            branch_count: count.into(),
            accumulator: s(slot),
        },
        Some(slot),
        Some(next),
    ))
}

fn nested(handler: StepIdx) -> Fallible<CompiledWorkflow> {
    let mut call = n(2, action(), Some(3), Some(3));
    call.routing.error = crate::workflow::ErrorRouting::Handler {
        handler,
        error_slot: None,
    };
    let nodes = vec![
        start(0, &[1, 6], 7, 1),
        start(1, &[2, 3, 4], 5, 2),
        call,
        n(3, K::Nop, None, Some(4)),
        n(4, K::Nop, None, Some(5)),
        join(5, 3, 2)?,
        n(6, K::Nop, None, Some(7)),
        join(7, 2, 1)?,
        n(8, K::Nop, None, Some(9)),
        finish(9, 0),
    ];
    Ok(CompiledWorkflow::from_parts_unchecked(make_parts(
        nodes,
        vec![],
        vec![],
    )))
}

#[test]
fn summary_failure_releases_only_exited_nested_groups() -> Fallible<()> {
    for (handler, retained) in [(p(3), 5), (p(6), 2), (p(8), 0)] {
        let plan = nested(handler)?;
        let frame = ReplayEngine::new(&plan)
            .replay_frame_at_boundary_with_inputs(
                handler,
                &mut ValueStore::default(),
                &[(s(0), SlotValue::I64(1), Taint::Clean)],
                |_| Some(crate::replay::ReplaySuspensionOutcome::ActionFailed { handler }),
            )
            .map_err(|e| format!("summary: {e:?}"))?;
        check_assert_eq!(frame.step_state(p(2))?, crate::StepState::Failed);
        check_assert_eq!(frame.parallel_in_flight(), retained, "{handler:?}");
    }
    Ok(())
}

#[test]
fn summary_failure_after_reentry_ignores_prior_successful_join() -> Fallible<()> {
    use crate::replay::ReplaySuspensionOutcome::{ActionFailed, ActionResult};
    let mut nodes = failure();
    nodes.get_mut(2).ok_or("missing join")?.routing.next = Some(p(0)).into();
    let plan = CompiledWorkflow::from_parts_unchecked(make_parts(nodes, vec![], vec![]));
    let mut outcomes = [
        ActionResult {
            value: SlotValue::I64(7),
            taint: Taint::Clean,
        },
        ActionFailed { handler: p(3) },
    ]
    .into_iter();
    let frame = ReplayEngine::new(&plan)
        .replay_frame_at_boundary_with_inputs(
            p(3),
            &mut ValueStore::default(),
            &[(s(0), SlotValue::I64(1), Taint::Clean)],
            |_| outcomes.next(),
        )
        .map_err(|e| format!("second pass: {e:?}"))?;
    check_assert_eq!(outcomes.len(), 0);
    check_assert_eq!(frame.step_state(p(2))?, crate::StepState::Pending);
    check_assert_eq!(frame.parallel_in_flight(), 0);
    Ok(())
}

// Nested groups are rejected at admission. Exercise the defensive frame-level
// path independently of admission, with no synthetic step-state writes.
#[test]
fn nested_failure_after_checkpoint_keeps_only_outer_lanes() -> Fallible<()> {
    let plan = nested(p(6))?;
    let before = ReplayEngine::new(&plan)
        .replay_frame_up_to(p(2), &mut ValueStore::default())
        .map_err(|e| format!("before suspension: {e:?}"))?;
    check_assert_eq!(before.parallel_in_flight(), 5);
    let bytes = postcard::to_allocvec(&before.checkpoint_v1())?;
    let mut restored = RunFrame::from_checkpoint_v1(postcard::from_bytes(&bytes)?)
        .map_err(|e| format!("restore: {e:?}"))?;
    let next = crate::replay::suspension::apply(
        &plan,
        plan.node(restored.pc()).ok_or("missing action")?,
        &mut restored,
        SuspensionKind::ActionPending,
        crate::replay::ReplaySuspensionOutcome::ActionFailed { handler: p(6) },
    )
    .map_err(|e| format!("after restart: {e:?}"))?;
    check_assert_eq!(next, p(6));
    check_assert_eq!(restored.parallel_in_flight(), 2);
    Ok(())
}
