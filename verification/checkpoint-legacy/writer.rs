//! Run only against temporary stores created here. The old reader is a separate process.
use std::{num::NonZeroUsize, path::Path, process::Command, sync::Arc};
use vb_core::{RunId, RuntimePolicy, TenantId, capability::CapabilitySet, workflow::WorkflowParts};
use vb_runtime::{
    journal::StorageRuntimeJournal,
    runtime::{RunImage, Runtime},
    shard::ShardConfig,
};
use vb_storage::{FjallJournal, JournalEvent, constants::KEYSPACE_RUN_CHECKPOINT};

type Check<T = ()> = Result<T, Box<dyn std::error::Error>>;
const RUN: RunId = RunId::new(43_043);
const EXTRA: &str = "unrecognized_future_table";
fn open(path: &Path) -> Check<(Arc<FjallJournal>, Runtime)> {
    let db = Arc::new(FjallJournal::open(path, None)?);
    let runtime = Runtime::new(
        NonZeroUsize::MIN,
        ShardConfig {
            command_queue_capacity: 16,
            trace_capacity: 16,
            step_budget_per_tick: 1,
            max_active_runs: 4,
            max_open_gates: 1024,
            policy: RuntimePolicy::Strict,
        },
        StorageRuntimeJournal::shared_strict(db.clone()),
    )?;
    Ok((db, runtime))
}
fn seed(path: &Path) -> Check {
    let (db, mut runtime) = open(path)?;
    let hex = include_str!("../../crates/vb_runtime/tests/fixtures/checkpoint/wait.hex")
        .split_whitespace()
        .collect::<String>();
    assert_eq!(hex.len() % 2, 0);
    let bytes = hex
        .as_bytes()
        .chunks_exact(2)
        .map(|pair| Ok(u8::from_str_radix(std::str::from_utf8(pair)?, 16)?))
        .collect::<Check<Vec<_>>>()?;
    let parts: WorkflowParts = postcard::from_bytes(&bytes)?;
    let plan = vb_core::workflow::try_from_parts_detected(parts)?;
    vb_storage::submit_artifact_with_contracts(&db, &plan, RuntimePolicy::Strict, &[])?;
    runtime.submit_direct_with_tenant(RUN, plan, CapabilitySet::empty(), TenantId::new(1))?;
    for _ in 0..2 {
        runtime.tick_all()?;
        let rows = db.events_for_run_full(RUN)?;
        let image = runtime
            .image_of_rows(RUN, &rows)?
            .ok_or("missing live image")?;
        db.put_checkpoint(RUN, image.covers().last, &image.store()?)?;
    }
    runtime.tick_all()?; // pause at a timer with a suffix after both images
    db.persist_strict()?;
    Ok(())
}

// Only strip the checkpoint keyspace on disposable copies of the closed store.
fn control(path: &Path, extra: bool) -> Check<tempfile::TempDir> {
    let dir = tempfile::tempdir()?;
    assert!(
        Command::new("cp")
            .arg("-R")
            .arg(path.join("."))
            .arg(dir.path())
            .status()?
            .success()
    );
    let db = fjall::Database::builder(dir.path()).open()?;
    assert!(db.keyspace_exists(KEYSPACE_RUN_CHECKPOINT));
    db.delete_keyspace(db.keyspace(
        KEYSPACE_RUN_CHECKPOINT,
        fjall::KeyspaceCreateOptions::default,
    )?)?;
    assert!(!db.keyspace_exists(KEYSPACE_RUN_CHECKPOINT));
    if extra {
        db.keyspace(EXTRA, fjall::KeyspaceCreateOptions::default)?
            .insert(b"sentinel", b"untouched")?;
    }
    db.persist(fjall::PersistMode::SyncAll)?;
    Ok(dir)
}
fn compare(path: &Path, terminal: bool) -> Check {
    let (rows, images, product) = {
        let (db, runtime) = open(path)?;
        (
            db.events_for_run_full(RUN)?,
            db.checkpoints(RUN)?,
            runtime.recover_product(RUN)?,
        )
    };
    assert_eq!(
        matches!(rows.last(), Some(JournalEvent::RunCancelled { .. })),
        terminal
    );
    assert_eq!(product.is_resumable(), !terminal);
    assert_eq!(images.len(), if terminal { 0 } else { 2 });
    for (seq, bytes) in &images {
        assert_eq!(RunImage::load(bytes)?.covers().last, *seq);
    }
    let plain = control(path, false)?;
    let extra = control(path, true)?;
    let reader = std::env::var_os("LEGACY_READER").ok_or("missing reader")?;
    let result = Command::new(reader)
        .arg(plain.path())
        .arg(extra.path())
        .arg(path)
        .stderr(std::process::Stdio::inherit())
        .output()?;
    assert!(result.status.success());
    assert_eq!(
        result.stdout,
        postcard::to_allocvec(&rows)?,
        "old reader returned different events"
    );
    for control in [&plain, &extra] {
        let db = fjall::Database::builder(control.path()).open()?;
        assert!(
            !db.keyspace_exists(KEYSPACE_RUN_CHECKPOINT),
            "reader is not legacy"
        );
        if control.path() == extra.path() {
            assert!(db.keyspace_exists(EXTRA));
            assert_eq!(
                db.keyspace(EXTRA, fjall::KeyspaceCreateOptions::default)?
                    .get(b"sentinel")?
                    .as_deref(),
                Some(b"untouched".as_slice())
            );
        }
    }
    let (db, runtime) = open(path)?;
    assert_eq!(db.events_for_run_full(RUN)?, rows);
    assert_eq!(db.checkpoints(RUN)?, images);
    assert_eq!(runtime.recover_product(RUN)?, product);
    Ok(())
}
#[test]
fn pre_checkpoint_reader_recovers_strict_journal_before_and_after_terminal_pruning() -> Check {
    let dir = tempfile::tempdir()?;
    seed(dir.path())?;
    compare(dir.path(), false)?;
    {
        let (db, mut runtime) = open(dir.path())?;
        runtime.recover_stored_run(RUN)?;
        runtime.cancel_run(RUN)?;
        runtime.tick_all()?;
        db.persist_strict()?;
    }
    compare(dir.path(), true)
}
