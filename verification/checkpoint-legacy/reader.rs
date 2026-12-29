//! Compiled only against the parent of the first checkpoint-keyspace commit.
use std::{num::NonZeroUsize, path::Path, sync::Arc};
use vb_core::{RunId, RuntimePolicy};
use vb_runtime::{
    journal::StorageRuntimeJournal, recovery::RuntimeRecoveryProduct, runtime::Runtime,
    shard::ShardConfig,
};
use vb_storage::{FjallJournal, JournalEvent};

type Check<T> = Result<T, Box<dyn std::error::Error>>;
fn read(path: &Path) -> Check<(Vec<JournalEvent>, RuntimeRecoveryProduct)> {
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
    let run = RunId::new(43_043);
    Ok((db.events_for_run_full(run)?, runtime.recover_product(run)?))
}
fn main() -> Check<()> {
    let mut paths = std::env::args_os().skip(1);
    let baseline = read(Path::new(&paths.next().ok_or("missing baseline")?))?;
    assert!(!baseline.0.is_empty());
    match baseline.0.last() {
        Some(JournalEvent::RunCancelled { .. }) => assert!(matches!(
            baseline.1,
            RuntimeRecoveryProduct::CannotResume(_)
        )),
        _ => assert!(baseline.1.is_resumable()),
    }
    for label in ["unknown keyspace", "production journal"] {
        let actual = read(Path::new(&paths.next().ok_or("missing case")?))?;
        assert_eq!(actual, baseline, "legacy rows or recovery changed: {label}");
    }
    std::io::Write::write_all(&mut std::io::stdout(), &postcard::to_allocvec(&baseline.0)?)?;
    Ok(())
}
