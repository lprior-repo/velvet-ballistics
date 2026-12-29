use super::{E, EventSeq, FjallJournal, RUN, SlotIdx, StepIdx, TestResult, WorkflowDigest};
use crate::{
    RunHeaderRecord, RunInputsRecord, RunSubmission, WorkflowSourceRecord, admission,
    journal::startup_discovery::StartupRunState,
    recovery::complete_scalar::{ReplayImage, RunReplay},
};
use std::num::NonZeroUsize;
use vb_core::{CompiledWorkflow, RuntimePolicy, SlotValue, WorkflowId};
const POLICY: RuntimePolicy = RuntimePolicy::Strict;

pub(super) fn check() -> TestResult {
    let plan = crate::executor::issuance_test_support::minimal_workflow()?;
    let dir = super::project(
        suffix()?,
        |db| submit(db, &plan),
        |db, rows, prefix| observe(db, plan.digest(), rows, prefix),
    )?;
    let db = FjallJournal::open(dir.path(), None)?;
    check_condition!(db.checkpoints(RUN)?.is_empty());
    lookup(&db, plan.digest(), true)?;
    Ok(())
}

fn observe(db: &FjallJournal, digest: WorkflowDigest, rows: &[E], prefix: usize) -> TestResult {
    let restored = lookup(db, digest, false)?;
    let mut replay = RunReplay::new(&restored, &[], None, RUN)?;
    for row in rows {
        replay.push(row)?;
    }
    match prefix {
        1 => check_condition!(db.checkpoints(RUN)?.is_empty()),
        3 => {
            let image = replay.image().ok_or("not paused after constant")?;
            check_assert_eq!(image.last_seq(), 6);
            db.put_checkpoint(RUN, EventSeq::new(6), &postcard::to_allocvec(&image)?)?;
        }
        4 => finish(db, &restored, rows, replay)?,
        _ => return Err("unexpected scalar prefix".into()),
    }
    Ok(())
}

fn suffix() -> TestResult<[E; 4]> {
    let start = |seq, step| E::StepStarted {
        run: RUN,
        seq: EventSeq::new(seq),
        step: StepIdx::new(step),
        attempt: 1,
    };
    let write = E::SlotWrittenEvent {
        run: RUN,
        seq: EventSeq::new(5),
        slot: SlotIdx::ZERO,
        value: Some(postcard::to_allocvec(&SlotValue::I64(42))?),
        extra: Some(
            crate::slot_extra::encode_slot_written_extra(vb_core::Taint::Clean, None)
                .map_err(|_| "taint")?,
        ),
        attempt: 1,
    };
    Ok([start(4, 0), write, succeeded(6, 0), start(7, 1)])
}

fn submit(db: &FjallJournal, plan: &CompiledWorkflow) -> TestResult {
    check_condition!(db.compiled_ir_for_source_digest(plan.digest())?.is_none());
    let source = b"queue crash scalar".to_vec();
    let source = WorkflowSourceRecord {
        digest: WorkflowDigest::from_bytes(blake3::hash(&source).into()),
        source,
    };
    let artifact = admission::prepare_compiled_artifact(plan, POLICY, &[])?;
    let inputs = RunInputsRecord::new(RUN, artifact.digest, source.digest, plan, Box::default())?;
    let header = RunHeaderRecord {
        run: RUN,
        workflow_id: WorkflowId::new(0),
        compiled_digest: plan.digest(),
        status: 0,
        accepted_at_ms: 123,
    };
    db.commit_run_submission(
        &RunSubmission::new(source, artifact, inputs, header)?,
        POLICY,
    )?;
    lookup(db, plan.digest(), false)?;
    Ok(())
}

fn lookup(db: &FjallJournal, digest: WorkflowDigest, over: bool) -> TestResult<CompiledWorkflow> {
    let record = db
        .compiled_ir_for_source_digest(digest)?
        .ok_or("lost artifact")?;
    let pinned = db.run_inputs(RUN)?.ok_or("lost inputs")?.artifact_digest();
    check_assert_eq!(record.digest, pinned);
    discovery(db, pinned, over)?;
    let plan = admission::verify_accepted_artifact(&postcard::from_bytes(&record.ir)?)?;
    check_assert_eq!(plan.digest(), digest);
    Ok(plan)
}

fn discovery(db: &FjallJournal, pinned: WorkflowDigest, over: bool) -> TestResult {
    let mut found = Vec::new();
    db.try_for_each_startup_run_bounded::<crate::JournalError, _>(
        NonZeroUsize::MAX,
        NonZeroUsize::MAX,
        |entry| {
            let correct = matches!(
                (entry.state, over),
                (StartupRunState::Live, false) | (StartupRunState::Over, true)
            );
            found.push((
                entry.run,
                entry.admission.map(|a| (a.artifact, a.policy)),
                correct,
            ));
            Ok(())
        },
    )?;
    check_assert_eq!(found, [(RUN, Some((pinned, POLICY)), true)]);
    Ok(())
}

fn finish(
    db: &FjallJournal,
    plan: &CompiledWorkflow,
    rows: &[E],
    mut replay: RunReplay<'_>,
) -> TestResult {
    let images = db.checkpoints(RUN)?;
    let [(seq, bytes)] = images.as_slice() else {
        return Err("expected one checkpoint".into());
    };
    let image: ReplayImage = postcard::from_bytes(bytes)?;
    check_assert_eq!((*seq, image.last_seq()), (EventSeq::new(6), 6));
    let mut resumed = RunReplay::from_image(plan, image)?;
    resumed.push(rows.last().ok_or("missing last row")?)?;
    // Outside QueueCrash: finish the restored run via the strict terminal batch.
    let tail = terminal();
    for event in &tail {
        replay.push(event)?;
        resumed.push(event)?;
    }
    compare(replay, resumed)?;
    db.append_strict_batch(&tail)?;
    Ok(())
}

fn terminal() -> [E; 2] {
    [
        succeeded(8, 1),
        E::RunFinished {
            run: RUN,
            seq: EventSeq::new(9),
            result: SlotIdx::ZERO,
            attempt: 1,
        },
    ]
}

fn compare(replay: RunReplay<'_>, resumed: RunReplay<'_>) -> TestResult {
    let (frame, store) = replay.finish()?;
    let (restored, values) = resumed.finish()?;
    check_assert_eq!(restored.read_slot(SlotIdx::ZERO)?, &SlotValue::I64(42));
    check_assert_eq!(frame.checkpoint_v1(), restored.checkpoint_v1());
    check_assert_eq!(store.checkpoint_v1(), values.checkpoint_v1());
    Ok(())
}

fn succeeded(seq: u64, step: u16) -> E {
    E::StepSucceeded {
        run: RUN,
        seq: EventSeq::new(seq),
        step: StepIdx::new(step),
        output: SlotIdx::ZERO,
    }
}
