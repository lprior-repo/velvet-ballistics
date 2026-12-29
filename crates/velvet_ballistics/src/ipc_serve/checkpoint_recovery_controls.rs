//! Negative controls for the server adapter, not synthetic CheckpointReport inputs.
use super::{CheckpointConfig, Checkpoints, RunId, Runtime};
use std::{num::NonZeroUsize, sync::Arc};
use vb_core::RuntimePolicy;
use vb_runtime::{
    RuntimeError, journal::StorageRuntimeJournal, runtime::RunImage, shard::ShardConfig,
};
use vb_storage::FjallJournal;

type Check<T = ()> = Result<T, Box<dyn std::error::Error>>;
const RUN: RunId = RunId::new(987654321);

fn engine(db: &Arc<FjallJournal>) -> Check<Runtime> {
    Ok(Runtime::new(
        NonZeroUsize::MIN,
        ShardConfig {
            step_budget_per_tick: 1,
            policy: RuntimePolicy::Strict,
            ..Default::default()
        },
        StorageRuntimeJournal::shared_strict(db.clone()),
    )?)
}

fn corrupt(image: &RunImage) -> Check<Vec<u8>> {
    let mut bytes = image.store()?;
    *bytes.last_mut().ok_or("empty checkpoint")? ^= 1;
    check_assert_eq!(
        RunImage::load(&bytes),
        Err(vb_runtime::recovery::image::ImageRefusal::Digest)
    );
    Ok(bytes)
}

#[test]
fn corrupt_candidates_and_duplicate_recovery_drain_once() -> Check {
    let dir = tempfile::tempdir()?;
    let db = Arc::new(FjallJournal::open(dir.path(), None)?);
    let plan = vb_compile::compile_workflow(include_bytes!(
        "../../../vb_runtime/tests/fixtures/checkpoint/wait.yaml"
    ))
    .map_err(|e| format!("{e:?}"))?;
    vb_storage::submit_artifact_with_contracts(&db, &plan, RuntimePolicy::Strict, &[])?;
    let mut source = engine(&db)?;
    source.submit_direct(RUN, plan)?;
    source.tick_all()?;
    let old = source
        .image_of_rows(RUN, &db.events_for_run_full(RUN)?)?
        .ok_or("seed cut")?;
    db.put_checkpoint(RUN, old.covers().last, &old.store()?)?;
    source.tick_all()?;
    let rows = db.events_for_run_full(RUN)?;
    let new = source.image_of_rows(RUN, &rows)?.ok_or("delay cut")?;
    check_condition!(new.covers().last > old.covers().last);
    db.put_checkpoint(RUN, new.covers().last, &corrupt(&new)?)?;
    // Between-step installation legitimately runs the next step. Stop at
    // the wait so all three installs must leave the full journal unchanged.
    source.tick_all()?;
    let rows = db.events_for_run_full(RUN)?;
    check_condition!(matches!(
        rows.last(),
        Some(vb_storage::JournalEvent::WaitScheduledEvent { .. })
    ));
    db.persist_strict()?;
    drop(source);
    drop(db);
    let db = Arc::new(FjallJournal::open(dir.path(), None)?);
    check_assert_eq!(db.checkpoints(RUN)?.len(), 2);
    let mut shadow = Checkpoints::new(CheckpointConfig::parse(None, None, Some("shadow"))?);
    let mut target = engine(&db)?;
    shadow.recover(&mut target, RUN)?;
    check_assert_eq!(target.occupancy().runs, 1);
    check_assert_eq!(
        shadow.recover(&mut target, RUN),
        Err(RuntimeError::RunAlreadyExists)
    );
    check_assert_eq!(
        shadow.take_lines(),
        [
            "checkpoint startup: attempts=2 selected=1 shadow_matches=1 shadow_mismatches=0",
            "checkpoint rejected: reason=Image.Digest count=1",
        ]
    );
    check_condition!(shadow.take_lines().is_empty());
    // Now neither slot is usable. Count both refusals, not just the attempt.
    db.put_checkpoint(RUN, old.covers().last, &corrupt(&old)?)?;
    check_assert_eq!(
        db.checkpoints(RUN)?,
        vec![
            (old.covers().last, corrupt(&old)?),
            (new.covers().last, corrupt(&new)?),
        ]
    );
    let mut on = Checkpoints::new(CheckpointConfig::parse(None, None, Some("on"))?);
    let mut full = engine(&db)?;
    on.recover(&mut full, RUN)?;
    check_assert_eq!(full.occupancy().runs, 1);
    check_assert_eq!(
        on.take_lines(),
        [
            "checkpoint startup: attempts=1 selected=0 shadow_matches=0 shadow_mismatches=0",
            "checkpoint rejected: reason=Image.Digest count=2",
        ]
    );
    check_condition!(on.take_lines().is_empty());
    let mut off = Checkpoints::new(CheckpointConfig::parse(Some("0"), None, Some("on"))?);
    let mut baseline = engine(&db)?;
    off.recover(&mut baseline, RUN)?;
    check_assert_eq!(baseline.occupancy().runs, 1);
    check_assert_eq!(
        off.recover(&mut baseline, RUN),
        Err(RuntimeError::RunAlreadyExists)
    );
    check_condition!(off.take_lines().is_empty());
    check_assert_eq!(db.events_for_run_full(RUN)?, rows);
    Ok(())
}
