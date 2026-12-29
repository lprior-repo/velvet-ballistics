use super::{
    Arc, CapabilitySet, NonZeroUsize, RunId, Runtime, RuntimeError, VolatileRuntimeJournal,
    capacity, runtime_config,
};
use vb_core::ids::TenantId;
use vb_storage::EventSeq;

type Check = Result<(), Box<dyn std::error::Error>>;
const RUN: RunId = RunId::new(801);
const TENANT: TenantId = TenantId::new(8);

fn scenario(rows: &[&str], path: &str, owned: bool) -> Check {
    let workflow = crate::shard::lifecycle::tests::charged_finish_plan()?;
    let unit = vb_core::budget::AggregateResourceBudget::from_workflow(&workflow)?.max_cost_units;
    check_condition!(unit > 0);
    let pair = unit.checked_mul(2).ok_or("quota overflow")?;
    // Four tenant admission rows fit. On the owned path the drive batch cannot
    // follow them, so the production submit handler must retain its live owner.
    let journal = Arc::new(VolatileRuntimeJournal::with_capacity(
        NonZeroUsize::new(if owned { 4 } else { 64 }).ok_or("zero capacity")?,
    ));
    let mut runtime = Runtime::new(NonZeroUsize::MIN, runtime_config(), journal.clone())?;
    runtime.set_shard_aggregate_capacity(0, capacity(2))?;
    runtime.set_resource_quotas(pair, pair)?;
    let shard = runtime.shards.first_mut().ok_or("no shard")?;
    shard.set_resource_quotas(unit, pair);
    shard.seed_journal_sequence(RUN, EventSeq::new(1))?;
    if owned {
        shard.checked_out_run_insert(RunId::new(803))?;
    }
    for (index, row) in rows.iter().enumerate() {
        let fields = row.split('|').collect::<Vec<_>>();
        let &[route, held, pc, cap, cost, cursor] = fields.as_slice() else {
            return Err((*row).into());
        };
        check_assert_eq!(route, path);
        check_assert_eq!(held, if owned { "TRUE" } else { "FALSE" });
        check_assert_eq!(pc.parse::<usize>()?, index.saturating_add(1));
        match pc {
            "1" => {
                let result = runtime.set_shard_aggregate_capacity(0, capacity(1));
                if owned {
                    check_assert_eq!(
                        result,
                        Err(RuntimeError::UnsupportedOperation {
                            operation: "aggregate_budget_required"
                        })
                    );
                } else {
                    result?;
                }
            }
            "2" if path == "Drive" => {
                runtime
                    .shard_for(RUN)?
                    .enqueue(crate::shard::ShardCommand::SubmitTenantScoped {
                        run: RUN,
                        workflow: workflow.clone(),
                        caps: CapabilitySet::empty(),
                        tenant: TENANT,
                    })?
            }
            "2" => runtime
                .shard_for_mut(RUN)?
                .reserve_admission_quota(RUN, Some(TENANT), unit)?,
            "3" => {
                check_condition!(matches!(
                    runtime.set_resource_quotas(pair, 0),
                    Err(RuntimeError::ResourceQuotaExceeded {
                        resource: "global_quota_cost_units",
                        ..
                    })
                ));
                check_condition!(matches!(
                    runtime.shard_for_mut(RUN)?.reserve_admission_quota(
                        RunId::new(802),
                        Some(TENANT),
                        1
                    ),
                    Err(RuntimeError::ResourceQuotaExceeded {
                        resource: "tenant_quota_cost_units",
                        ..
                    })
                ));
            }
            "4" => {
                let shard = runtime.shard_for_mut(RUN)?;
                match path {
                    "Drive" => {
                        if owned {
                            check_assert_eq!(
                                shard.tick(),
                                Err(RuntimeError::JournalFull { capacity: 4 })
                            );
                            check_assert_eq!(journal.snapshot()?.len(), 4);
                        } else {
                            check_assert_eq!(shard.tick(), Ok(true));
                        }
                        check_assert_eq!(shard.run_state_contains(RUN), owned);
                        check_assert_eq!(shard.terminal_runs_contains(RUN), !owned);
                    }
                    "State" => shard.release_state_quota(RUN)?,
                    "Shutdown" => shard.release_all_admission_quotas()?,
                    _ => return Err(path.to_owned().into()),
                }
            }
            _ => return Err((*row).into()),
        }
        let shard = runtime.shard_for(RUN)?;
        let expected = cost
            .parse::<u64>()?
            .checked_mul(unit)
            .ok_or("cost overflow")?;
        check_assert_eq!(
            shard.ledger.aggregate_capacity,
            Some(capacity(cap.parse()?))
        );
        check_assert_eq!(shard.global_cost_usage(), expected);
        check_assert_eq!(shard.usage_snapshot().tenant_cost_usage(TENANT)?, expected);
        let queued = path == "Drive" && matches!(pc, "2" | "3");
        check_assert_eq!(shard.command_queue.holds_submission_of(RUN), queued);
        let claimed = expected != 0 && !queued;
        check_assert_eq!(shard.charged_quotas.len(), usize::from(claimed));
        check_assert_eq!(shard.charged_quotas.contains_key(&RUN), claimed);
        let sequence = match (cursor, path, pc) {
            ("1", "Drive", "4") => Some(EventSeq::new(5)),
            ("1", _, _) => Some(EventSeq::new(1)),
            _ => None,
        };
        check_assert_eq!(shard.journal_seq_get(RUN), sequence);
    }
    Ok(())
}

#[test]
fn admission_cleanup_replays_tlc_paths() -> Check {
    let rows = include_str!("../../tests/fixtures/admission_cleanup.txt")
        .lines()
        .collect::<Vec<_>>();
    check_assert_eq!(rows.len(), 16);
    for (path_rows, (path, owned)) in rows.chunks_exact(4).zip([
        ("Drive", false),
        ("Drive", true),
        ("Shutdown", false),
        ("State", false),
    ]) {
        scenario(path_rows, path, owned)?;
    }
    Ok(())
}
