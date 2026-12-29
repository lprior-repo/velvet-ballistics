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

fn wait_plan() -> Check<vb_core::CompiledWorkflow> {
    let hex = include_str!("fixtures/checkpoint/wait.hex")
        .split_whitespace()
        .collect::<String>();
    assert_eq!(hex.len() % 2, 0);
    let bytes = hex
        .as_bytes()
        .chunks_exact(2)
        .map(|pair| Ok(u8::from_str_radix(std::str::from_utf8(pair)?, 16)?))
        .collect::<Check<Vec<_>>>()?;
    let parts: WorkflowParts = postcard::from_bytes(&bytes)?;
    Ok(vb_core::workflow::try_from_parts_detected(parts)?)
}

// Persist the first pause, then advance two more steps to the open timer before closing Fjall.
fn pause(path: &Path, tenant: TenantId) -> Check<usize> {
    let (db, mut runtime) = open(path)?;
    let plan = wait_plan()?;
    vb_storage::submit_artifact_with_contracts(&db, &plan, RuntimePolicy::Strict, &[])?;
    runtime.submit_direct_with_tenant(RUN, plan, CapabilitySet::empty(), tenant)?;
    runtime.tick_all()?;
    let prefix = db.events_for_run_full(RUN)?;
    let image = runtime
        .image_of_rows(RUN, &prefix)?
        .ok_or("no pause after seed")?;
    db.put_checkpoint(RUN, image.covers().last, &image.store()?)?;
    runtime.tick_all()?;
    runtime.tick_all()?;
    db.persist_strict()?;
    Ok(prefix.len())
}

#[test]
fn reopened_checkpoint_and_suffix_match_complete_replay() -> Check {
    let dir = tempfile::tempdir()?;
    let cut = pause(dir.path(), TenantId::new(1))?;
    let (db, runtime) = open(dir.path())?;
    let rows = db.events_for_run_full(RUN)?;
    let (prefix, suffix) = rows.split_at(cut);
    assert!(suffix.len() > 1);
    let image = stored(&db)?;
    let full = runtime.recover_product(RUN)?;
    let RuntimeRecoveryProduct::Resumable(product) = &full else {
        return Err("full replay failed to resume".into());
    };
    assert_eq!(
        product.boundary_kind(),
        RecoveredRunBoundaryKind::WaitingTimer
    );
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
    let full = runtime.recover_product(RUN)?;
    assert!(full.is_resumable());
    assert_eq!(
        runtime.recover_product_from_image(RUN, stored(&db)?, head, digest, tail)?,
        full
    );
    // Even if the caller supplies the foreign digest, admission must come from the local journal.
    for (given, reason) in [
        (digest, ImageRefusal::Digest),
        (foreign.covers().rows_digest, ImageRefusal::Plan),
    ] {
        let result = runtime.recover_product_from_image(RUN, foreign.clone(), head, given, tail);
        assert!(
            matches!(result, Err(RuntimeError::Recovery { ref error }) if error == &reason.to_string()),
            "expected {reason}, got {result:?}"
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

#[test]
fn startup_falls_back_through_stored_candidates_and_resets_report() -> Check {
    use vb_runtime::runtime::{CheckpointReport, CheckpointStartup};
    let dir = tempfile::tempdir()?;
    pause(dir.path(), TenantId::new(1))?;
    let (db, mut runtime) = open(dir.path())?;
    let old = stored(&db)?.covers().last;
    let rows = db.events_for_run_full(RUN)?;
    let new = rows.last().ok_or("empty journal")?.seq();
    assert!(new > old);
    db.put_checkpoint(RUN, new, b"broken")?;
    let full = runtime.recover_product(RUN)?;
    let mut report = CheckpointReport::default();
    let on = CheckpointStartup::On { max_bytes: 1 << 20 };
    let shadow = CheckpointStartup::Shadow { max_bytes: 1 << 20 };
    for mode in [on, shadow] {
        let result = runtime.recover_stored_product_with_checkpoint(RUN, mode, &mut report)?;
        assert_eq!(result, full);
        assert_eq!(report.selected, Some(old));
        assert_eq!(report.shadow_match, (mode == shadow).then_some(true));
        assert_eq!(report.rejected.len(), 1);
    }
    let off = CheckpointStartup::default();
    assert_eq!(off, CheckpointStartup::Off);
    assert_eq!(runtime.recover_stored_product_with_checkpoint(RUN, off, &mut report)?, full);
    assert_eq!(report, CheckpointReport::default());
    let tiny = CheckpointStartup::On { max_bytes: 1 };
    assert_eq!(runtime.recover_stored_product_with_checkpoint(RUN, tiny, &mut report)?, full);
    assert_eq!(report.selected, None);
    assert_eq!(report.rejected.len(), 2);
    runtime.recover_stored_run_with_checkpoint(RUN, on, &mut report)?;
    assert_eq!(report.selected, Some(old));
    assert_eq!(runtime.occupancy().runs, 1);
    Ok(())
}

// Reopen after poisoning both retained slots. Neither selecting the product nor
// installing it may leak a rejected candidate or append recovery-only rows.
fn expect_full_startup(
    path: &Path,
    reasons: [vb_runtime::runtime::CheckpointRejection; 2],
) -> Check {
    use vb_runtime::runtime::{CheckpointReport, CheckpointStartup};
    let (db, mut runtime) = open(path)?;
    let rows = db.events_for_run_full(RUN)?;
    assert_eq!(db.checkpoints(RUN)?.len(), 2);
    let full = runtime.recover_product(RUN)?;
    assert!(full.is_resumable());
    let mode = CheckpointStartup::On { max_bytes: 1 << 20 };
    let expected = CheckpointReport {
        selected: None,
        shadow_match: None,
        rejected: reasons.into(),
    };
    let mut report = CheckpointReport::default();
    let recovered = runtime.recover_stored_product_with_checkpoint(RUN, mode, &mut report)?;
    assert_eq!(recovered, full);
    assert_eq!(report, expected);
    assert_eq!(runtime.occupancy().runs, 0);
    runtime.recover_stored_run_with_checkpoint(RUN, mode, &mut report)?;
    assert_eq!(report, expected);
    assert_eq!(runtime.occupancy().runs, 1);
    assert_eq!(db.events_for_run_full(RUN)?, rows);
    Ok(())
}

#[test]
fn startup_rejects_wrong_key_then_damaged_digest_before_full_install() -> Check {
    use vb_runtime::runtime::CheckpointRejection::{Image, PrefixMismatch};
    let dir = tempfile::tempdir()?;
    pause(dir.path(), TenantId::new(1))?;
    {
        let (db, _) = open(dir.path())?;
        let image = stored(&db)?;
        let old = image.covers().last;
        let rows = db.events_for_run_full(RUN)?;
        let newest = rows.last().ok_or("empty journal")?.seq();
        assert!(newest > old);
        let mut damaged = image.store()?;
        *damaged.last_mut().ok_or("empty image")? ^= 1;
        assert_eq!(RunImage::load(&damaged), Err(ImageRefusal::Digest));
        db.put_checkpoint(RUN, old, &damaged)?;
        db.put_checkpoint(RUN, newest, &image.store()?)?;
        db.persist_strict()?;
    }
    expect_full_startup(dir.path(), [PrefixMismatch, Image(ImageRefusal::Digest)])
}

#[test]
fn startup_rejects_outside_key_then_foreign_prefix_before_full_install() -> Check {
    use vb_runtime::runtime::CheckpointRejection::{OutsideJournal, PrefixMismatch};
    let source = tempfile::tempdir()?;
    let target = tempfile::tempdir()?;
    let cut = pause(source.path(), TenantId::new(1))?;
    assert_eq!(pause(target.path(), TenantId::new(2))?, cut);
    {
        let (other, _) = open(source.path())?;
        let foreign = stored(&other)?;
        let (db, _) = open(target.path())?;
        let local = stored(&db)?;
        assert_eq!(local.covers().last, foreign.covers().last);
        assert_ne!(local.covers().rows_digest, foreign.covers().rows_digest);
        db.put_checkpoint(RUN, local.covers().last, &foreign.store()?)?;
        // The all-ones sequence is reserved by storage.
        let outside = vb_storage::EventSeq::new(u64::MAX - 1);
        db.put_checkpoint(RUN, outside, &local.store()?)?;
        db.persist_strict()?;
    }
    expect_full_startup(target.path(), [OutsideJournal, PrefixMismatch])
}
