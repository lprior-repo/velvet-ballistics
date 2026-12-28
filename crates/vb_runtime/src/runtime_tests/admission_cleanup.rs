use super::{NonZeroUsize, RunId, Runtime, RuntimeError, capacity, runtime_config};
use vb_core::ids::TenantId;
use vb_storage::EventSeq;

type Check = Result<(), Box<dyn std::error::Error>>;
const RUN: RunId = RunId::new(801);
const TENANT: TenantId = TenantId::new(8);

fn scenario(rows: &[&str], path: &str, owned: bool) -> Check {
    let mut runtime =
        Runtime::new_for_tests_and_benchmarks_only(NonZeroUsize::MIN, runtime_config())?;
    runtime.set_shard_aggregate_capacity(0, capacity(2))?;
    runtime.set_resource_quotas(2, 2)?;
    let shard = runtime.shards.first_mut().ok_or("no shard")?;
    shard.set_resource_quotas(1, 2);
    shard.seed_journal_sequence(RUN, EventSeq::new(1))?;
    if owned {
        shard.checked_out_run_insert(RUN)?;
    }
    for (index, row) in rows.iter().enumerate() {
        let fields = row.split('|').collect::<Vec<_>>();
        let &[route, held, pc, cap, cost, cursor] = fields.as_slice() else {
            return Err((*row).into());
        };
        assert_eq!(route, path);
        assert_eq!(held, if owned { "TRUE" } else { "FALSE" });
        assert_eq!(pc.parse::<usize>()?, index + 1);
        match pc {
            "1" => {
                let result = runtime.set_shard_aggregate_capacity(0, capacity(1));
                if owned {
                    assert_eq!(
                        result,
                        Err(RuntimeError::UnsupportedOperation {
                            operation: "aggregate_budget_required"
                        })
                    );
                } else {
                    result?;
                }
            }
            "2" => runtime
                .shard_for_mut(RUN)?
                .reserve_admission_quota(RUN, Some(TENANT), 1)?,
            "3" => {
                assert!(matches!(
                    runtime.set_resource_quotas(2, 0),
                    Err(RuntimeError::ResourceQuotaExceeded {
                        resource: "global_quota_cost_units",
                        ..
                    })
                ));
                assert!(matches!(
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
                    "Drive" => shard.replay_failed_drive_cleanup(RUN)?,
                    "State" => shard.release_state_quota(RUN)?,
                    "Shutdown" => shard.release_all_admission_quotas()?,
                    _ => return Err(path.to_owned().into()),
                }
            }
            _ => return Err((*row).into()),
        }
        let shard = runtime.shard_for(RUN)?;
        let expected = cost.parse::<u64>()?;
        assert_eq!(
            shard.ledger.aggregate_capacity,
            Some(capacity(cap.parse()?))
        );
        assert_eq!(shard.global_cost_usage(), expected);
        assert_eq!(shard.usage_snapshot().tenant_cost_usage(TENANT)?, expected);
        assert_eq!(shard.charged_quotas.len(), cost.parse::<usize>()?);
        assert_eq!(shard.charged_quotas.contains_key(&RUN), expected != 0);
        assert_eq!(
            shard.journal_seq_get(RUN),
            (cursor == "1").then_some(EventSeq::new(1))
        );
    }
    Ok(())
}

#[test]
fn admission_cleanup_replays_tlc_paths() -> Check {
    let rows = include_str!("../../tests/fixtures/admission_cleanup.txt")
        .lines()
        .collect::<Vec<_>>();
    assert_eq!(rows.len(), 16);
    for (path, owned) in [
        ("Drive", false),
        ("Drive", true),
        ("Shutdown", false),
        ("State", false),
    ] {
        let start = rows
            .iter()
            .position(|row| {
                row.starts_with(&format!(
                    "{path}|{}|1|",
                    if owned { "TRUE" } else { "FALSE" }
                ))
            })
            .ok_or("missing initial row")?;
        scenario(rows.get(start..start + 4).ok_or("short path")?, path, owned)?;
    }
    Ok(())
}
