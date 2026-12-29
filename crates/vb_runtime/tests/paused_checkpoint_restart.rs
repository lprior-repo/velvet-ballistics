use std::{num::NonZeroUsize, path::Path, sync::Arc};
use vb_core::{
    capability::CapabilitySet,
    ids::{RunId, TenantId},
    policy::RuntimePolicy,
    workflow::WorkflowParts,
};
use vb_runtime::{
    RuntimeError,
    journal::StorageRuntimeJournal,
    recovery::{RecoveredRunBoundaryKind, RuntimeRecoveryProduct, image::ImageRefusal},
    runtime::{RunImage, Runtime},
    shard::ShardConfig,
};
use vb_storage::{
    FjallJournal,
    recovery::{ActionReplayTracker, RecoveryError, replay_events},
};

type Check<T = ()> = Result<T, Box<dyn std::error::Error>>;
const RUN: RunId = RunId::new(43_043);

fn open(path: &Path) -> Check<(Arc<FjallJournal>, Runtime)> {
    let db = Arc::new(FjallJournal::open(path, None)?);
    let config = ShardConfig {
        command_queue_capacity: 16,
        trace_capacity: 16,
        step_budget_per_tick: 1,
        max_active_runs: 4,
        max_open_gates: 1024,
        policy: RuntimePolicy::Strict,
    };
    let runtime = Runtime::new(
        NonZeroUsize::MIN,
        config,
        StorageRuntimeJournal::shared_strict(db.clone()),
    )?;
    Ok((db, runtime))
}

fn plan_from(hex: &str) -> Check<vb_core::CompiledWorkflow> {
    let hex = hex.split_whitespace().collect::<String>();
    assert_eq!(hex.len() % 2, 0);
    let bytes = hex
        .as_bytes()
        .chunks_exact(2)
        .map(|pair| Ok(u8::from_str_radix(std::str::from_utf8(pair)?, 16)?))
        .collect::<Check<Vec<_>>>()?;
    let parts: WorkflowParts = postcard::from_bytes(&bytes)?;
    Ok(vb_core::workflow::try_from_parts_detected(parts)?)
}

// Persist after the seed, then close Fjall between steps or at the open timer.
fn pause(path: &Path, tenant: TenantId) -> Check<usize> {
    advance(path, tenant, true)
}

fn advance(path: &Path, tenant: TenantId, timer: bool) -> Check<usize> {
    let (db, mut runtime) = open(path)?;
    let plan = plan_from(include_str!("fixtures/checkpoint/wait.hex"))?;
    vb_storage::submit_artifact_with_contracts(&db, &plan, RuntimePolicy::Strict, &[])?;
    runtime.submit_direct_with_tenant(RUN, plan, CapabilitySet::empty(), tenant)?;
    runtime.tick_all()?;
    let prefix = db.events_for_run_full(RUN)?;
    let image = runtime
        .image_of_rows(RUN, &prefix)?
        .ok_or("no pause after seed")?;
    db.put_checkpoint(RUN, image.covers().last, &image.store()?)?;
    runtime.tick_all()?;
    if timer {
        runtime.tick_all()?;
    }
    db.persist_strict()?;
    Ok(prefix.len())
}

#[test]
fn reopened_checkpoint_and_suffix_match_complete_replay() -> Check {
    let dir = tempfile::tempdir()?;
    let cut = advance(dir.path(), TenantId::new(1), false)?;
    let (db, runtime) = open(dir.path())?;
    let rows = db.events_for_run_full(RUN)?;
    let (prefix, suffix) = rows.split_at(cut);
    assert!(suffix.len() > 1);
    let image = stored(&db)?;
    let full = runtime.recover_product(RUN)?;
    let RuntimeRecoveryProduct::Resumable(product) = &full else {
        return Err("full replay failed to resume".into());
    };
    assert_eq!(product.boundary_kind(), RecoveredRunBoundaryKind::None);
    let resumed = runtime.recover_product_from_image(
        RUN,
        image,
        prefix,
        RunImage::rows_digest(prefix)?,
        suffix,
    )?;
    assert_eq!(resumed, full);
    Ok(())
}

fn stored(db: &FjallJournal) -> Check<RunImage> {
    let images = db.checkpoints(RUN)?;
    let [(seq, bytes)] = images.as_slice() else {
        return Err("expected one stored image".into());
    };
    let image = RunImage::load(bytes)?;
    assert_eq!(image.covers().last, *seq);
    Ok(image)
}

#[test]
fn same_run_and_plan_cannot_import_another_tenants_pause() -> Check {
    let source = tempfile::tempdir()?;
    let target = tempfile::tempdir()?;
    let cut = pause(source.path(), TenantId::new(1))?;
    assert_eq!(pause(target.path(), TenantId::new(2))?, cut);
    let (other, _) = open(source.path())?;
    let foreign = stored(&other)?;
    let (db, runtime) = open(target.path())?;
    let rows = db.events_for_run_full(RUN)?;
    let (head, tail) = rows.split_at(cut);
    let digest = RunImage::rows_digest(head)?;
    let result = runtime.recover_product_from_image(RUN, foreign, head, digest, tail);
    assert!(
        matches!(result, Err(RuntimeError::Recovery { ref error }) if error == &ImageRefusal::Digest.to_string())
    );
    let full = runtime.recover_product(RUN)?;
    assert!(full.is_resumable());
    assert_eq!(
        runtime.recover_product_from_image(RUN, stored(&db)?, head, digest, tail)?,
        full
    );
    Ok(())
}

#[test]
fn journal_plan_is_checked_independently_of_the_covered_digest() -> Check {
    let source = tempfile::tempdir()?;
    pause(source.path(), TenantId::new(1))?;
    let (other, _) = open(source.path())?;
    let foreign = stored(&other)?;
    let target = tempfile::tempdir()?;
    let (db, mut runtime) = open(target.path())?;
    let plan = plan_from(include_str!("fixtures/checkpoint/question.hex"))?;
    vb_storage::submit_artifact_with_contracts(&db, &plan, RuntimePolicy::Strict, &[])?;
    runtime.submit_direct_with_tenant(RUN, plan, CapabilitySet::empty(), TenantId::new(1))?;
    runtime.tick_all()?;
    let head = db.events_for_run_full(RUN)?;
    assert!(runtime.recover_product(RUN)?.is_resumable());
    // Supply the image digest to isolate the independent journal admission check.
    let digest = foreign.covers().rows_digest;
    let result = runtime.recover_product_from_image(RUN, foreign, &head, digest, &[]);
    assert!(
        matches!(result, Err(RuntimeError::Recovery { ref error }) if error == &ImageRefusal::Plan.to_string()),
        "{result:?}"
    );
    Ok(())
}

#[test]
fn changing_only_the_tenant_invalidates_the_covered_prefix() -> Check {
    let dir = tempfile::tempdir()?;
    let cut = pause(dir.path(), TenantId::new(1))?;
    let (db, runtime) = open(dir.path())?;
    let mut rows = db.events_for_run_full(RUN)?;
    let (head, tail) = rows.split_at_mut(cut);
    let image = stored(&db)?;
    for row in head.iter_mut() {
        if let vb_storage::JournalEvent::TenantAdmissionEvent { tenant, .. } = row {
            assert_eq!(*tenant, TenantId::new(1));
            *tenant = TenantId::new(2);
        }
    }
    let digest = RunImage::rows_digest(head)?;
    assert_ne!(digest, image.covers().rows_digest);
    let result = runtime.recover_product_from_image(RUN, image, head, digest, tail);
    assert!(
        matches!(result,Err(RuntimeError::Recovery{ref error}) if error==&ImageRefusal::Digest.to_string())
    );
    Ok(())
}

#[test]
fn timer_suffix_matches_the_fold_from_row_zero() -> Check {
    let dir = tempfile::tempdir()?;
    let cut = pause(dir.path(), TenantId::new(1))?;
    let (db, runtime) = open(dir.path())?;
    let rows = db.events_for_run_full(RUN)?;
    let (head, tail) = rows.split_at(cut);
    // Scalar timer recovery leaves the default store implicit. Both folds materialize it.
    let all = runtime.image_of_rows(RUN, &rows)?.ok_or("no timer image")?;
    let expected =
        runtime.recover_product_from_image(RUN, all, &rows, RunImage::rows_digest(&rows)?, &[])?;
    let actual = runtime.recover_product_from_image(
        RUN,
        stored(&db)?,
        head,
        RunImage::rows_digest(head)?,
        tail,
    )?;
    assert_eq!(actual, expected);
    let full = runtime.recover_product(RUN)?;
    assert_eq!(actual, full);
    for result in [actual, full] {
        let RuntimeRecoveryProduct::Resumable(product) = result else {
            return Err("timer not resumable".into());
        };
        assert_eq!(
            product.boundary_kind(),
            RecoveredRunBoundaryKind::WaitingTimer
        );
    }
    Ok(())
}

#[test]
fn a_hole_after_the_pause_cannot_resume() -> Check {
    let dir = tempfile::tempdir()?;
    let cut = pause(dir.path(), TenantId::new(1))?;
    let (db, runtime) = open(dir.path())?;
    let rows = db.events_for_run_full(RUN)?;
    let (head, tail) = rows.split_at(cut);
    let image = stored(&db)?;
    let digest = RunImage::rows_digest(head)?;
    replay_events(&rows, &mut ActionReplayTracker::new(), &[])?;
    assert!(tail.len() >= 3);
    for missing in 0..tail.len() - 1 {
        let mut damaged = rows.clone();
        damaged.remove(cut + missing);
        let replay = replay_events(&damaged, &mut ActionReplayTracker::new(), &[]);
        assert!(
            matches!(replay, Err(RecoveryError::ReplayDivergence { ref detail, .. })
            if detail.contains("journal sequence violation")),
            "{replay:?}"
        );
        let broken = &damaged[cut..];
        let result = runtime.recover_product_from_image(RUN, image.clone(), head, digest, broken);
        assert!(
            matches!(result, Err(RuntimeError::Recovery { .. })),
            "missing suffix row {missing}: {result:?}"
        );
    }
    Ok(())
}

#[test]
fn damaged_checkpoint_does_not_poison_reopened_journal() -> Check {
    let dir = tempfile::tempdir()?;
    pause(dir.path(), TenantId::new(1))?;
    let expected = {
        let (db, runtime) = open(dir.path())?;
        let full = runtime.recover_product(RUN)?;
        assert!(full.is_resumable());
        let image = stored(&db)?;
        let mut bytes = image.store()?;
        *bytes.last_mut().ok_or("empty checkpoint")? ^= 1;
        db.put_checkpoint(RUN, image.covers().last, &bytes)?;
        full
    };
    let (db, mut runtime) = open(dir.path())?;
    let images = db.checkpoints(RUN)?;
    let [(_, bytes)] = images.as_slice() else {
        return Err("lost damaged checkpoint".into());
    };
    assert_eq!(RunImage::load(bytes), Err(ImageRefusal::Digest));
    assert_eq!(runtime.recover_product(RUN)?, expected);
    runtime.recover_stored_run(RUN)?;
    Ok(())
}
