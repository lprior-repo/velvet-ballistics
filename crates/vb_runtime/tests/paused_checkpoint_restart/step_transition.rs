use super::*;
use vb_core::StepIdx;
use vb_storage::{
    JournalEvent as E,
    recovery::{replay::summary::apply::summarize_with_workflow, replay_events_for_plan},
};

const SKIPPED_TO: StepIdx = StepIdx::new(2);

// ReplayOrder.Extend on the acyclic seed -> delay -> hold plan. Keep the
// successful write, run, attempt and sequence intact, changing only the edge.
fn forge_jump(tail: &mut [E]) -> Check {
    let [
        E::StepStarted {
            step: start,
            attempt: 1,
            ..
        },
        E::SlotWrittenEvent { slot, .. },
        E::StepSucceeded {
            step: end, output, ..
        },
    ] = tail
    else {
        return Err("expected one successful delay step".into());
    };
    check_assert_eq!((*start, *end), (StepIdx::new(1), StepIdx::new(1)));
    check_assert_eq!(slot, output);
    *start = SKIPPED_TO;
    *end = SKIPPED_TO;
    Ok(())
}

fn check_storage(rows: &[E], plan: &vb_core::CompiledWorkflow) -> Check {
    // A monotonic check alone cannot distinguish this from the original.
    check_assert_eq!(
        replay_events(rows, &mut ActionReplayTracker::new(), &[])?,
        rows
    );
    for result in [
        summarize_with_workflow(rows, plan).map(|_| ()),
        replay_events_for_plan(rows, &mut ActionReplayTracker::new(), plan, &[]).map(|_| ()),
    ] {
        check_condition!(
            matches!(result, Err(RecoveryError::ReplayDivergence { step, ref detail })
            if step == SKIPPED_TO && detail == "step 2 is not a control successor of step 0"),
            "{result:?}"
        );
    }
    Ok(())
}

#[test]
fn contiguous_success_cannot_skip_delay() -> Check {
    let dir = tempfile::tempdir()?;
    let cut = advance(dir.path(), TenantId::new(1), false)?;
    let (db, runtime) = open(dir.path())?;
    let plan = plan_from(include_str!("../fixtures/checkpoint/wait.hex"))?;
    let mut rows = db.events_for_run_full(RUN)?;
    check_assert_eq!(
        summarize_with_workflow(&rows, &plan)?
            .summary()
            .steps_succeeded,
        2
    );
    check_assert_eq!(
        replay_events_for_plan(&rows, &mut ActionReplayTracker::new(), &plan, &[])?,
        rows
    );
    forge_jump(rows.get_mut(cut..).ok_or("missing suffix to forge")?)?;
    check_storage(&rows, &plan)?;
    let (head, tail) = rows.split_at(cut);
    let result = runtime.recover_product_from_image(
        RUN,
        stored(&db)?,
        head,
        RunImage::rows_digest(head)?,
        tail,
    );
    assert_edge_refusal(result);
    check_full_run(plan, tail)
}

fn check_full_run(plan: vb_core::CompiledWorkflow, tail: &[E]) -> Check {
    let dir = tempfile::tempdir()?;
    let (db, mut runtime) = open(dir.path())?;
    vb_storage::submit_artifact_with_contracts(&db, &plan, RuntimePolicy::Strict, &[])?;
    runtime.submit_direct_with_tenant(RUN, plan, CapabilitySet::empty(), TenantId::new(1))?;
    runtime.tick_all()?;
    db.append_strict_batch(tail)?;
    let result = runtime.recover_product(RUN);
    assert_edge_refusal(result);
    Ok(())
}

fn assert_edge_refusal(result: Result<RuntimeRecoveryProduct, RuntimeError>) {
    assert!(
        matches!(result, Err(RuntimeError::Recovery { ref error }) if error == "replay divergence at step StepIdx(2): StepStarted differs from replay control edge"),
        "{result:?}"
    );
}
