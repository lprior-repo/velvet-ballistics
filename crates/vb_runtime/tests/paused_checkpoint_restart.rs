#[macro_use]
#[path = "../../vb_storage/src/test_assertions.rs"]
mod test_assertions;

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
    check_assert_eq!(hex.len() % 2, 0);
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
    check_condition!(suffix.len() > 1);
    let image = stored(&db)?;
    let full = runtime.recover_product(RUN)?;
    let RuntimeRecoveryProduct::Resumable(product) = &full else {
        return Err("full replay failed to resume".into());
    };
    check_assert_eq!(product.boundary_kind(), RecoveredRunBoundaryKind::None);
    let resumed = runtime.recover_product_from_image(
        RUN,
        image,
        prefix,
        RunImage::rows_digest(prefix)?,
        suffix,
    )?;
    check_assert_eq!(resumed, full);
    Ok(())
}

fn stored(db: &FjallJournal) -> Check<RunImage> {
    let images = db.checkpoints(RUN)?;
    let [(seq, bytes)] = images.as_slice() else {
        return Err("expected one stored image".into());
    };
    let image = RunImage::load(bytes)?;
    check_assert_eq!(image.covers().last, *seq);
    Ok(image)
}

#[test]
fn same_run_and_plan_cannot_import_another_tenants_pause() -> Check {
    let source = tempfile::tempdir()?;
    let target = tempfile::tempdir()?;
    let cut = pause(source.path(), TenantId::new(1))?;
    check_assert_eq!(pause(target.path(), TenantId::new(2))?, cut);
    let (other, _) = open(source.path())?;
    let foreign = stored(&other)?;
    let (db, runtime) = open(target.path())?;
    let rows = db.events_for_run_full(RUN)?;
    let (head, tail) = rows.split_at(cut);
    let digest = RunImage::rows_digest(head)?;
    let result = runtime.recover_product_from_image(RUN, foreign, head, digest, tail);
    check_condition!(
        matches!(result, Err(RuntimeError::Recovery { ref error }) if error == &ImageRefusal::Digest.to_string())
    );
    let full = runtime.recover_product(RUN)?;
    check_condition!(full.is_resumable());
    check_assert_eq!(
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
    check_condition!(runtime.recover_product(RUN)?.is_resumable());
    // Supply the image digest to isolate the independent journal admission check.
    let digest = foreign.covers().rows_digest;
    let result = runtime.recover_product_from_image(RUN, foreign, &head, digest, &[]);
    check_condition!(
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
            check_assert_eq!(*tenant, TenantId::new(1));
            *tenant = TenantId::new(2);
        }
    }
    let digest = RunImage::rows_digest(head)?;
    check_assert_ne!(digest, image.covers().rows_digest);
    let result = runtime.recover_product_from_image(RUN, image, head, digest, tail);
    check_condition!(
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
    check_assert_eq!(actual, expected);
    let full = runtime.recover_product(RUN)?;
    check_assert_eq!(actual, full);
    for result in [actual, full] {
        let RuntimeRecoveryProduct::Resumable(product) = result else {
            return Err("timer not resumable".into());
        };
        check_assert_eq!(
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
    check_condition!(tail.len() >= 3);
    for missing in 0..tail.len() - 1 {
        let mut damaged = rows.clone();
        damaged.remove(cut + missing);
        let replay = replay_events(&damaged, &mut ActionReplayTracker::new(), &[]);
        check_condition!(
            matches!(replay, Err(RecoveryError::ReplayDivergence { ref detail, .. })
            if detail.contains("journal sequence violation")),
            "{replay:?}"
        );
        let broken = damaged.get(cut..).ok_or("missing damaged suffix")?;
        let result = runtime.recover_product_from_image(RUN, image.clone(), head, digest, broken);
        check_condition!(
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
        check_condition!(full.is_resumable());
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
    check_assert_eq!(RunImage::load(bytes), Err(ImageRefusal::Digest));
    check_assert_eq!(runtime.recover_product(RUN)?, expected);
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
    check_condition!(new > old);
    db.put_checkpoint(RUN, new, b"broken")?;
    let full = runtime.recover_product(RUN)?;
    let mut report = CheckpointReport::default();
    let on = CheckpointStartup::On { max_bytes: 1 << 20 };
    let shadow = CheckpointStartup::Shadow { max_bytes: 1 << 20 };
    for mode in [on, shadow] {
        let result = runtime.recover_stored_product_with_checkpoint(RUN, mode, &mut report)?;
        check_assert_eq!(result, full);
        check_assert_eq!(report.selected, Some(old));
        check_assert_eq!(report.shadow_match, (mode == shadow).then_some(true));
        check_assert_eq!(report.rejected.len(), 1);
    }
    let off = CheckpointStartup::default();
    check_assert_eq!(off, CheckpointStartup::Off);
    check_assert_eq!(
        runtime.recover_stored_product_with_checkpoint(RUN, off, &mut report)?,
        full
    );
    check_assert_eq!(report, CheckpointReport::default());
    let tiny = CheckpointStartup::On { max_bytes: 1 };
    check_assert_eq!(
        runtime.recover_stored_product_with_checkpoint(RUN, tiny, &mut report)?,
        full
    );
    check_assert_eq!(report.selected, None);
    check_assert_eq!(report.rejected.len(), 2);
    runtime.recover_stored_run_with_checkpoint(RUN, on, &mut report)?;
    check_assert_eq!(report.selected, Some(old));
    check_assert_eq!(runtime.occupancy().runs, 1);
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
    check_assert_eq!(db.checkpoints(RUN)?.len(), 2);
    let full = runtime.recover_product(RUN)?;
    check_condition!(full.is_resumable());
    let mode = CheckpointStartup::On { max_bytes: 1 << 20 };
    let expected = CheckpointReport {
        selected: None,
        shadow_match: None,
        rejected: reasons.into(),
    };
    let mut report = CheckpointReport::default();
    let recovered = runtime.recover_stored_product_with_checkpoint(RUN, mode, &mut report)?;
    check_assert_eq!(recovered, full);
    check_assert_eq!(report, expected);
    check_assert_eq!(runtime.occupancy().runs, 0);
    runtime.recover_stored_run_with_checkpoint(RUN, mode, &mut report)?;
    check_assert_eq!(report, expected);
    check_assert_eq!(runtime.occupancy().runs, 1);
    check_assert_eq!(db.events_for_run_full(RUN)?, rows);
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
        check_condition!(newest > old);
        let mut damaged = image.store()?;
        *damaged.last_mut().ok_or("empty image")? ^= 1;
        check_assert_eq!(RunImage::load(&damaged), Err(ImageRefusal::Digest));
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
    check_assert_eq!(pause(target.path(), TenantId::new(2))?, cut);
    {
        let (other, _) = open(source.path())?;
        let foreign = stored(&other)?;
        let (db, _) = open(target.path())?;
        let local = stored(&db)?;
        check_assert_eq!(local.covers().last, foreign.covers().last);
        check_assert_ne!(local.covers().rows_digest, foreign.covers().rows_digest);
        db.put_checkpoint(RUN, local.covers().last, &foreign.store()?)?;
        // The all-ones sequence is reserved by storage.
        let outside = vb_storage::EventSeq::new(u64::MAX - 1);
        db.put_checkpoint(RUN, outside, &local.store()?)?;
        db.persist_strict()?;
    }
    expect_full_startup(target.path(), [OutsideJournal, PrefixMismatch])
}

mod owned_list {
    use super::*;
    use vb_core::workflow::{CompiledInputConstraint, CompiledInputSlot, InputSlotKind};
    use vb_core::{CompiledWorkflow, SlotIdx, SlotValue, Taint, ValueStore, WorkflowDigest};
    use vb_runtime::runtime::{CheckpointReport, CheckpointStartup};
    use vb_storage::{
        OwnedRunInputsRecordV1, RunHeaderRecord, RunSubmission, WorkflowSourceRecord,
    };

    fn owned_plan() -> Check<(CompiledWorkflow, SlotIdx, WorkflowSourceRecord)> {
        // Keep the two scalar writes and wait, adding an independent retained list root.
        let source = include_str!("fixtures/checkpoint/wait.yaml")
            .replace(
                "steps:",
                "inputs: {items: {is: list, of: number, max: 2}}\nsteps:",
            )
            .into_bytes();
        let digest = WorkflowDigest::from_bytes(blake3::hash(&source).into());
        let mut parts = plan_from(include_str!("fixtures/checkpoint/wait.hex"))?.to_parts();
        let slot = SlotIdx::new(parts.slot_count);
        parts.slot_count = parts.slot_count.checked_add(1).ok_or("no input slot")?;
        parts.input_slots = Box::new([CompiledInputSlot {
            slot,
            kind: InputSlotKind::List,
            constraint: CompiledInputConstraint::required(),
        }]);
        parts.digest = WorkflowDigest::from_bytes([0; 32]);
        parts.semantic_source_identity = None;
        let canonical = postcard::to_allocvec(&parts)?;
        parts.digest = WorkflowDigest::from_bytes(blake3::hash(&canonical).into());
        let plan = vb_core::workflow::try_from_parts_detected(parts)?;
        Ok((plan, slot, WorkflowSourceRecord { digest, source }))
    }

    fn submit(db: &FjallJournal, runtime: &Runtime) -> Check<SlotIdx> {
        let (plan, slot, source) = owned_plan()?;
        let mut store = ValueStore::with_max_slots(plan.resource_contract().max_slots);
        let id = store.insert_list_with_taint(
            Box::new([SlotValue::I64(13), SlotValue::I64(29)]),
            Box::new([Taint::Clean, Taint::Random]),
        )?;
        let roots = Box::new([(slot, SlotValue::List(id), Taint::Random)]);
        let bundle =
            vb_core::root_bundle::OwnedRootBundle::new(roots, store.checkpoint_v1(), &plan)?;
        let policy = RuntimePolicy::Strict;
        let artifact = vb_storage::admission::prepare_compiled_artifact(&plan, policy, &[])?;
        let digest = source.digest;
        let inputs = OwnedRunInputsRecordV1::new(RUN, artifact.digest, digest, &bundle, &plan)?;
        let header = RunHeaderRecord {
            run: RUN,
            workflow_id: vb_core::WorkflowId::new(0),
            compiled_digest: plan.digest(),
            status: 0,
            accepted_at_ms: std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)?
                .as_millis()
                .try_into()?,
        };
        db.commit_run_submission(
            &RunSubmission::owned(source, artifact, inputs, header)?,
            policy,
        )?;
        runtime.activate_owned_submission(RUN, digest)?;
        Ok(slot)
    }

    fn check_list(runtime: &Runtime, slot: SlotIdx) -> Check {
        let state = runtime.inspect_run_state(RUN)?;
        let SlotValue::List(id) = *state.frame.read_slot(slot)? else {
            return Err("lost list root".into());
        };
        check_assert_eq!(state.frame.read_taint(slot)?, Taint::Random);
        check_assert_eq!(state.store.list(id)?.len(), 2);
        check_assert_eq!(
            state.store.list_item_with_taint(id, 0)?,
            (SlotValue::I64(13), Taint::Clean)
        );
        check_assert_eq!(
            state.store.list_item_with_taint(id, 1)?,
            (SlotValue::I64(29), Taint::Random)
        );
        Ok(())
    }

    fn persist(path: &Path) -> Check<(SlotIdx, vb_storage::EventSeq)> {
        let (db, mut runtime) = open(path)?;
        let slot = submit(&db, &runtime)?;
        runtime.tick_all()?;
        check_list(&runtime, slot)?;
        let rows = db.events_for_run_full(RUN)?;
        let image = runtime
            .image_of_rows(RUN, &rows)?
            .ok_or("missing owned pause")?;
        let seq = image.covers().last;
        db.put_checkpoint(RUN, seq, &image.store()?)?;
        runtime.tick_all()?;
        check_condition!(db.events_for_run_full(RUN)?.len() > rows.len());
        db.persist_strict()?;
        Ok((slot, seq))
    }

    #[test]
    fn checkpoint_preserves_owned_list_and_distinct_item_taints() -> Check {
        let dir = tempfile::tempdir()?;
        let (slot, seq) = persist(dir.path())?;
        let (_db, mut runtime) = open(dir.path())?;
        let full = runtime.recover_product(RUN)?;
        check_condition!(full.is_resumable());
        let on = CheckpointStartup::On { max_bytes: 1 << 20 };
        let mut report = CheckpointReport::default();
        check_assert_eq!(
            runtime.recover_stored_product_with_checkpoint(RUN, on, &mut report)?,
            full
        );
        check_assert_eq!(report.selected, Some(seq));
        check_condition!(report.rejected.is_empty());
        runtime.recover_stored_run_with_checkpoint(RUN, on, &mut report)?;
        check_assert_eq!(report.selected, Some(seq));
        check_condition!(report.rejected.is_empty());
        check_list(&runtime, slot)
    }
}

#[path = "paused_checkpoint_restart/step_transition.rs"]
mod step_transition;

#[path = "paused_checkpoint_restart/terminal_recovery.rs"]
mod terminal_recovery;

#[path = "paused_checkpoint_restart/retry_blob.rs"]
mod retry_blob;
