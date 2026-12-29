use super::{CheckpointRejection, CheckpointReport, CheckpointStartup, Runtime};
use crate::{RuntimeError, journal::StorageRuntimeJournal, shard::ShardConfig};
use std::{num::NonZeroUsize, sync::Arc};
use vb_core::{RunId, RuntimePolicy, capability::CapabilitySet, ids::TenantId};
use vb_storage::FjallJournal;

type Check<T = ()> = Result<T, Box<dyn std::error::Error>>;
const RUN: RunId = RunId::new(43043);

fn runtime(db: &Arc<FjallJournal>) -> Check<Runtime> {
    Ok(Runtime::new(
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
    )?)
}

fn replay([mode, fault, outcome, selected, retry]: [&str; 5]) -> Check {
    let dir = tempfile::tempdir()?;
    let db = Arc::new(FjallJournal::open(dir.path(), None)?);
    let hex = include_str!("../../tests/fixtures/checkpoint/wait.hex")
        .split_whitespace()
        .collect::<String>();
    check_assert_eq!(hex.len() % 2, 0);
    let bytes = hex
        .as_bytes()
        .chunks_exact(2)
        .map(|pair| Ok(u8::from_str_radix(std::str::from_utf8(pair)?, 16)?))
        .collect::<Check<Vec<_>>>()?;
    let plan = vb_core::workflow::try_from_parts_detected(postcard::from_bytes(&bytes)?)?;
    vb_storage::submit_artifact_with_contracts(&db, &plan, RuntimePolicy::Strict, &[])?;
    let mut source = runtime(&db)?;
    source.submit_direct_with_tenant(
        RUN,
        plan.clone(),
        CapabilitySet::empty(),
        TenantId::new(1),
    )?;
    source.tick_all()?;
    let image = source
        .image_of_rows(RUN, &db.events_for_run_full(RUN)?)?
        .ok_or("missing seed")?;
    let cut = image.covers().last;
    db.put_checkpoint(RUN, cut, &image.store()?)?;
    source.tick_all()?;
    source.tick_all()?;
    db.persist_strict()?;
    drop(source);
    let rows = db.events_for_run_full(RUN)?;
    let mut target = runtime(&db)?;
    if fault != "None" {
        // Leave a value reservation, not an owned run. Real shard admission
        // refuses the duplicate. Cleanup must release both independent charges.
        let shard = target.shard_for_mut(RUN)?;
        shard.reserve_run_budget(RUN, None, &plan)?;
        shard.charge_admission_quota(RUN, None, 1)?;
        if fault == "Drained" {
            target.quota.release(None, 1)?;
        }
    }
    let mode = match mode {
        "On" => CheckpointStartup::On { max_bytes: 1 << 20 },
        "Off" => CheckpointStartup::Off,
        _ => return Err("unknown mode".into()),
    };
    let mut report = CheckpointReport::default();
    let actual = target.recover_stored_run_with_checkpoint(RUN, mode, &mut report);
    let expected = match outcome {
        "Installed" => Ok(()),
        "Refused" => Err(RuntimeError::RunAlreadyExists),
        "CleanupFailed" => Err(RuntimeError::ResourceAccountingUnderflow {
            resource: "global_quota_cost_units",
        }),
        _ => return Err("unknown outcome".into()),
    };
    check_assert_eq!(actual, expected, "{mode:?} {fault}");
    check_assert_eq!(
        report,
        CheckpointReport {
            selected: (selected == "TRUE").then_some(cut),
            shadow_match: None,
            rejected: if retry == "TRUE" {
                vec![CheckpointRejection::Install]
            } else {
                vec![]
            },
        }
    );
    check_assert_eq!(target.occupancy().runs, if actual.is_ok() { 1 } else { 0 });
    check_assert_eq!(db.events_for_run_full(RUN)?, rows);
    if actual.is_err() {
        check_assert_eq!(target.global_cost_usage(), 0);
        // A failed release retains its charge. Repair the external ledger and
        // prove explicit cleanup succeeds before a fresh request can install.
        if fault == "Drained" {
            target.quota.reserve(None, 1)?;
            target.shard_for_mut(RUN)?.forget_refused_run(RUN)?;
            check_assert_eq!(target.global_cost_usage(), 0);
        }
        target.recover_stored_run_with_checkpoint(RUN, mode, &mut report)?;
        check_assert_eq!(target.occupancy().runs, 1);
        check_condition!(report.rejected.is_empty());
    }
    Ok(())
}

#[test]
fn checkpoint_cleanup_replays_tlc_endings() -> Check {
    let rows = include_str!("../../tests/fixtures/checkpoint/cleanup.tsv");
    check_assert_eq!(rows.lines().count(), 6);
    for row in rows.lines() {
        replay(
            row.split('\t')
                .collect::<Vec<_>>()
                .try_into()
                .map_err(|_| "bad cleanup row")?,
        )?;
    }
    Ok(())
}
