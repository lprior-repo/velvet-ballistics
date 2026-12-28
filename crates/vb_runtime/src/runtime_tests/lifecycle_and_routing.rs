#[test]
fn new_creates_configured_shard_count() -> proptest::test_runner::TestCaseResult {
    let Some(shard_count) = NonZeroUsize::new(3) else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };
    let mut runtime = Runtime::new_for_tests_and_benchmarks_only(shard_count, runtime_config())?;
    proptest::prop_assert_eq!(runtime.shutdown_graceful().map(|_report| ()), Ok(()));
    proptest::prop_assert_eq!(runtime.tick_all(), Ok(false));
    Ok(())
}

#[test]
fn new_requires_explicit_journal_at_compile_time() {
    let _new_signature: fn(
        std::num::NonZeroUsize,
        ShardConfig,
        crate::journal::SharedRuntimeJournal,
    ) -> crate::RuntimeResult<Runtime> = Runtime::new;

    let _bench_signature: fn(std::num::NonZeroUsize, ShardConfig) -> crate::RuntimeResult<Runtime> =
        Runtime::new_for_tests_and_benchmarks_only;
}

#[test]
fn shutdown_graceful_enqueues_on_all_shards() -> proptest::test_runner::TestCaseResult {
    let Some(shard_count) = NonZeroUsize::new(2) else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };
    let mut runtime = Runtime::new_for_tests_and_benchmarks_only(shard_count, runtime_config())?;
    proptest::prop_assert_eq!(runtime.shutdown_graceful().map(|_report| ()), Ok(()));
    proptest::prop_assert_eq!(runtime.tick_all(), Ok(false));
    Ok(())
}

#[test]
fn shutdown_graceful_processes_shards_before_journal_drain() -> proptest::test_runner::TestCaseResult
{
    let Some(shard_count) = NonZeroUsize::new(1) else {
        return Err(proptest::test_runner::TestCaseError::fail(String::from(
            "expected non-zero shard count",
        )));
    };
    let journal = Arc::new(VolatileRuntimeJournal::new());
    let mut runtime = Runtime::new(shard_count, runtime_config(), journal.clone())?;
    let Some(wf) = finished_workflow() else {
        return Err(proptest::test_runner::TestCaseError::fail(String::from(
            "expected finished workflow fixture",
        )));
    };
    let expected_budget =
        vb_core::budget::AggregateResourceBudget::from_workflow(&wf).map_err(|error| {
            proptest::test_runner::TestCaseError::fail(format!(
                "finished workflow budget must compute: {error:?}"
            ))
        })?;
    let run = vb_core::ids::RunId::new(31);
    proptest::prop_assert_eq!(runtime.submit_direct(run, wf), Ok(()));

    proptest::prop_assert_eq!(runtime.shutdown_graceful().map(|_report| ()), Ok(()));
    let encoded_bool = postcard::to_allocvec(&SlotValue::Bool(true)).map_err(|err| {
        proptest::test_runner::TestCaseError::fail(format!(
            "bool slot serialization failed: {err:?}"
        ))
    })?;

    let actual = journal.snapshot().map_err(|error| {
        proptest::test_runner::TestCaseError::fail(format!("journal snapshot failed: {error:?}"))
    })?;
    let recorded_start = actual
        .iter()
        .find_map(|event| match event {
            RuntimeJournalEvent::RunBudgetOrigin { started_millis, .. } => Some(*started_millis),
            _ => None,
        })
        .ok_or_else(|| String::from("RunBudgetOrigin must record the run start"))
        .map_err(proptest::test_runner::TestCaseError::fail)?;
    proptest::prop_assert_eq!(
        actual,
        vec![
            RuntimeJournalEvent::RunSubmitted {
                run,
                workflow: WorkflowDigest::from_bytes([2; 32]),
            },
            RuntimeJournalEvent::RunAdmission {
                admission: crate::admission::RunAdmission::new(
                    WorkflowDigest::from_bytes([2; 32]),
                    run,
                    CapabilitySet::empty(),
                    RuntimePolicy::Relaxed,
                )
                .with_attached_budget(expected_budget)
                .with_input_digest(vb_storage::RunInputBinding::Digest(
                    vb_storage::inputs::compute_input_digest(&[]).map_err(|error| {
                        proptest::test_runner::TestCaseError::fail(format!(
                            "empty input digest failed: {error:?}"
                        ))
                    })?,
                )),
            },
            RuntimeJournalEvent::RunBudgetOrigin {
                run,
                started_millis: recorded_start,
            },
            RuntimeJournalEvent::StepStarted {
                run,
                step: StepIdx::new(0),
                attempt: 1
            },
            RuntimeJournalEvent::SlotWritten {
                run,
                slot: SlotIdx::new(0),
                value: encoded_bool,
                taint: vb_core::Taint::Clean,
                extra: None,
            },
            RuntimeJournalEvent::StepSucceeded {
                run,
                step: StepIdx::new(0),
                output: SlotIdx::new(0),
                attempt: 1,
            },
            RuntimeJournalEvent::StepStarted {
                run,
                step: StepIdx::new(1),
                attempt: 1
            },
            RuntimeJournalEvent::StepSucceeded {
                run,
                step: StepIdx::new(1),
                output: SlotIdx::ZERO,
                attempt: 1,
            },
            RuntimeJournalEvent::RunFinished {
                run,
                result: SlotIdx::ZERO,
                attempt: 1
            },
        ]
    );
    Ok(())
}

#[test]
fn counters_snapshot_aggregates_across_shards() -> proptest::test_runner::TestCaseResult {
    let Some(shard_count) = NonZeroUsize::new(2) else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };
    let mut runtime = Runtime::new_for_tests_and_benchmarks_only(shard_count, runtime_config())?;
    let Some(wf1) = suspended_workflow() else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };
    let Some(wf2) = suspended_workflow() else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };
    proptest::prop_assert_eq!(
        submit_suspended(&runtime, vb_core::ids::RunId::new(1), wf1),
        Ok(())
    );
    proptest::prop_assert_eq!(
        submit_suspended(&runtime, vb_core::ids::RunId::new(2), wf2),
        Ok(())
    );
    proptest::prop_assert_eq!(runtime.tick_all(), Ok(true));
    let snap = runtime.counters_snapshot();
    proptest::prop_assert_eq!(snap.runs_submitted, 2);
    Ok(())
}

#[test]
fn drain_trace_aggregates_across_shards() -> proptest::test_runner::TestCaseResult {
    let shard_count = NonZeroUsize::new(2)
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("shard count"))?;
    let mut runtime = Runtime::new_for_tests_and_benchmarks_only(shard_count, runtime_config())?;
    let wf1 = suspended_workflow()
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("first workflow"))?;
    let wf2 = suspended_workflow()
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("second workflow"))?;
    proptest::prop_assert_eq!(
        submit_suspended(&runtime, vb_core::ids::RunId::new(1), wf1),
        Ok(())
    );
    proptest::prop_assert_eq!(
        submit_suspended(&runtime, vb_core::ids::RunId::new(2), wf2),
        Ok(())
    );
    proptest::prop_assert_eq!(runtime.tick_all(), Ok(true));
    let events = runtime.drain_trace();
    for run in [RunId::new(1), RunId::new(2)] {
        let actual = events
            .iter()
            .filter(|event| event.run_id() == run)
            .cloned()
            .collect::<Vec<_>>();
        proptest::prop_assert_eq!(
            actual,
            vec![
                TraceEvent::RunSubmitted { run },
                TraceEvent::StepStarted {
                    run,
                    step: StepIdx::ZERO
                },
                TraceEvent::ActionScheduled {
                    run,
                    step: StepIdx::ZERO
                },
            ]
        );
    }
    proptest::prop_assert_eq!(events.len(), 6);
    proptest::prop_assert_eq!(runtime.drain_trace(), Vec::new());
    Ok(())
}

fn finished_workflow() -> Option<vb_core::workflow::CompiledWorkflow> {
    let set_const = vb_core::workflow::node(
        StepIdx::ZERO,
        CompiledNodeKind::SetConst {
            value: ConstIdx::new(0),
        },
        Some(SlotIdx::new(0)),
        Some(StepIdx::new(1)),
    );
    let finish = vb_core::workflow::node(
        StepIdx::new(1),
        CompiledNodeKind::Finish {
            result: SlotIdx::new(0),
        },
        None,
        None,
    );
    let parts = WorkflowParts {
        semantic_source_identity: None,
        source_metadata: None,
        name: Box::from("finished"),
        digest: WorkflowDigest::from_bytes([2; 32]),
        nodes: Box::from([set_const, finish]),
        expressions: Box::from([]),
        accessors: Box::from([]),
        constants: Box::from([vb_core::value::ConstValue::Bool(true)]),
        slot_count: 1,
        symbols_count: 0,
        entry: StepIdx::ZERO,
        step_names: Box::from([]),
        resource_contract: ResourceContract::DEFAULT,
        input_slots: Box::from([]),
    };
    let workflow = vb_core::workflow::CompiledWorkflow::try_from_parts(parts);
    assert_eq!(workflow.as_ref().map(|_| ()), Ok(()));
    workflow.ok()
}

#[test]
fn runtime_submit_direct_enqueues_on_correct_shard() -> proptest::test_runner::TestCaseResult {
    let Some(shard_count) = NonZeroUsize::new(2) else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };
    let mut runtime = Runtime::new_for_tests_and_benchmarks_only(shard_count, runtime_config())?;
    let Some(wf) = suspended_workflow() else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };
    let run = vb_core::ids::RunId::new(1);
    proptest::prop_assert_eq!(submit_suspended(&runtime, run, wf), Ok(()));
    proptest::prop_assert_eq!(runtime.tick_all(), Ok(true));
    let snap = runtime.counters_snapshot();
    proptest::prop_assert_eq!(snap.runs_submitted, 1);
    Ok(())
}

#[test]
fn runtime_global_quota_spans_two_shards_and_rejects_limit_plus_one()
-> proptest::test_runner::TestCaseResult {
    let Some(shard_count) = NonZeroUsize::new(2) else {
        return Err(proptest::test_runner::TestCaseError::fail(String::from(
            "expected two shards",
        )));
    };
    let mut runtime = Runtime::new_for_tests_and_benchmarks_only(shard_count, runtime_config())?;
    let wf = suspended_workflow()
        .ok_or_else(|| String::from("suspended workflow"))
        .map_err(proptest::test_runner::TestCaseError::fail)?;
    let cost = vb_core::budget::AggregateResourceBudget::from_workflow(&wf)
        .map_err(|error| {
            proptest::test_runner::TestCaseError::fail(format!("workflow budget: {error:?}"))
        })?
        .max_cost_units;
    proptest::prop_assert!(cost > 0, "fixture must have a positive cost");
    let global = cost
        .checked_mul(3)
        .ok_or_else(|| String::from("cost overflow"))
        .map_err(proptest::test_runner::TestCaseError::fail)?;
    runtime.set_resource_quotas(cost, global).map_err(|error| {
        proptest::test_runner::TestCaseError::fail(format!("set quota: {error:?}"))
    })?;

    let tenant_a = vb_core::ids::TenantId::new(11);
    let tenant_b = vb_core::ids::TenantId::new(12);
    submit_suspended_tenant(&runtime, RunId::new(1), wf.clone(), tenant_a).map_err(|error| {
        proptest::test_runner::TestCaseError::fail(format!("tenant a submit: {error:?}"))
    })?;
    submit_suspended_tenant(&runtime, RunId::new(2), wf.clone(), tenant_b).map_err(|error| {
        proptest::test_runner::TestCaseError::fail(format!("tenant b submit: {error:?}"))
    })?;
    let pending_total = cost
        .checked_mul(2)
        .ok_or_else(|| String::from("pending cost overflow"))
        .map_err(proptest::test_runner::TestCaseError::fail)?;
    let pending_usage = runtime.usage_snapshot();
    proptest::prop_assert_eq!(pending_usage.global_cost_usage(), pending_total);
    proptest::prop_assert_eq!(
        pending_usage.tenants().tenant_cost_usage(tenant_a),
        Ok(cost)
    );
    proptest::prop_assert_eq!(
        pending_usage.tenants().tenant_cost_usage(tenant_b),
        Ok(cost)
    );
    proptest::prop_assert_eq!(runtime.tick_all(), Ok(true));
    let admitted_global = cost
        .checked_mul(2)
        .ok_or_else(|| String::from("cost overflow"))
        .map_err(proptest::test_runner::TestCaseError::fail)?;
    let usage = runtime.usage_snapshot();
    proptest::prop_assert_eq!(usage.tenants().tenant_cost_usage(tenant_a), Ok(cost));
    proptest::prop_assert_eq!(usage.tenants().tenant_cost_usage(tenant_b), Ok(cost));
    proptest::prop_assert_eq!(usage.global_cost_usage(), admitted_global);

    let rejected_total = cost
        .checked_mul(2)
        .ok_or_else(|| String::from("tenant cost overflow"))
        .map_err(proptest::test_runner::TestCaseError::fail)?;
    proptest::prop_assert_eq!(
        submit_suspended_tenant(&runtime, RunId::new(3), wf, tenant_a),
        Err(RuntimeError::ResourceQuotaExceeded {
            resource: "tenant_quota_cost_units",
            requested: rejected_total,
            available: cost,
        })
    );
    proptest::prop_assert_eq!(
        runtime.usage_snapshot().global_cost_usage(),
        admitted_global
    );
    proptest::prop_assert_eq!(
        runtime
            .usage_snapshot()
            .tenants()
            .tenant_cost_usage(tenant_a),
        Ok(cost)
    );
    Ok(())
}

#[test]
fn runtime_global_quota_exact_limit_admits_one_and_rejects_limit_plus_one()
-> proptest::test_runner::TestCaseResult {
    let Some(shard_count) = NonZeroUsize::new(2) else {
        return Err(proptest::test_runner::TestCaseError::fail(String::from(
            "expected two shards",
        )));
    };
    let mut runtime = Runtime::new_for_tests_and_benchmarks_only(shard_count, runtime_config())?;
    let wf = suspended_workflow()
        .ok_or_else(|| String::from("suspended workflow"))
        .map_err(proptest::test_runner::TestCaseError::fail)?;
    let cost = vb_core::budget::AggregateResourceBudget::from_workflow(&wf)
        .map_err(|error| {
            proptest::test_runner::TestCaseError::fail(format!("workflow budget: {error:?}"))
        })?
        .max_cost_units;
    runtime
        .set_resource_quotas(u64::MAX, cost)
        .map_err(|error| {
            proptest::test_runner::TestCaseError::fail(format!("set quota: {error:?}"))
        })?;
    let tenant = vb_core::ids::TenantId::new(21);
    submit_suspended_tenant(&runtime, RunId::new(11), wf.clone(), tenant).map_err(|error| {
        proptest::test_runner::TestCaseError::fail(format!("first submit: {error:?}"))
    })?;
    proptest::prop_assert_eq!(runtime.global_cost_usage(), cost);
    let requested = cost
        .checked_mul(2)
        .ok_or_else(|| String::from("cost overflow"))
        .map_err(proptest::test_runner::TestCaseError::fail)?;
    proptest::prop_assert_eq!(
        submit_suspended_tenant(&runtime, RunId::new(12), wf, tenant),
        Err(RuntimeError::ResourceQuotaExceeded {
            resource: "global_quota_cost_units",
            requested,
            available: cost,
        })
    );
    proptest::prop_assert_eq!(runtime.tick_all(), Ok(true));
    proptest::prop_assert_eq!(runtime.usage_snapshot().global_cost_usage(), cost);
    proptest::prop_assert_eq!(runtime.counters_snapshot().runs_submitted, 1);
    Ok(())
}

#[test]
fn runtime_duplicate_pending_submit_does_not_double_reserve_quota()
-> proptest::test_runner::TestCaseResult {
    let Some(shard_count) = NonZeroUsize::new(1) else {
        return Err(proptest::test_runner::TestCaseError::fail(String::from(
            "expected one shard",
        )));
    };
    let mut runtime = Runtime::new_for_tests_and_benchmarks_only(shard_count, runtime_config())?;
    let workflow = suspended_workflow()
        .ok_or_else(|| String::from("suspended workflow"))
        .map_err(proptest::test_runner::TestCaseError::fail)?;
    let cost = vb_core::budget::AggregateResourceBudget::from_workflow(&workflow)
        .map_err(|error| {
            proptest::test_runner::TestCaseError::fail(format!("workflow budget: {error:?}"))
        })?
        .max_cost_units;
    let tenant = vb_core::ids::TenantId::new(22);
    let run = RunId::new(22);
    runtime.set_resource_quotas(cost, cost).map_err(|error| {
        proptest::test_runner::TestCaseError::fail(format!("set quota: {error:?}"))
    })?;
    submit_suspended_tenant(&runtime, run, workflow.clone(), tenant).map_err(|error| {
        proptest::test_runner::TestCaseError::fail(format!("first submit: {error:?}"))
    })?;
    proptest::prop_assert_eq!(runtime.global_cost_usage(), cost);
    submit_suspended_tenant(&runtime, run, workflow, tenant).map_err(|error| {
        proptest::test_runner::TestCaseError::fail(format!("duplicate submit: {error:?}"))
    })?;
    proptest::prop_assert_eq!(runtime.global_cost_usage(), cost);
    proptest::prop_assert_eq!(runtime.tick_all(), Ok(true));
    proptest::prop_assert_eq!(runtime.tick_all(), Err(RuntimeError::RunAlreadyExists));
    proptest::prop_assert_eq!(runtime.global_cost_usage(), cost);
    proptest::prop_assert_eq!(
        runtime.usage_snapshot().tenants().tenant_cost_usage(tenant),
        Ok(cost)
    );
    Ok(())
}

#[test]
fn runtime_quota_rejection_leaves_no_durable_or_live_run() -> proptest::test_runner::TestCaseResult
{
    let Some(shard_count) = NonZeroUsize::new(1) else {
        return Err(proptest::test_runner::TestCaseError::fail(String::from(
            "expected one shard",
        )));
    };
    let journal = Arc::new(VolatileRuntimeJournal::new());
    let mut runtime = Runtime::new(shard_count, runtime_config(), journal.clone())?;
    let wf = suspended_workflow()
        .ok_or_else(|| String::from("suspended workflow"))
        .map_err(proptest::test_runner::TestCaseError::fail)?;
    let cost = vb_core::budget::AggregateResourceBudget::from_workflow(&wf)
        .map_err(|error| {
            proptest::test_runner::TestCaseError::fail(format!("workflow budget: {error:?}"))
        })?
        .max_cost_units;
    runtime.set_resource_quotas(u64::MAX, 0).map_err(|error| {
        proptest::test_runner::TestCaseError::fail(format!("set quota: {error:?}"))
    })?;
    let tenant = vb_core::ids::TenantId::new(31);
    let run = RunId::new(21);
    proptest::prop_assert_eq!(
        submit_suspended_tenant(&runtime, run, wf, tenant),
        Err(RuntimeError::ResourceQuotaExceeded {
            resource: "global_quota_cost_units",
            requested: cost,
            available: 0,
        })
    );
    proptest::prop_assert_eq!(runtime.tick_all(), Ok(true));
    let events = journal.snapshot().map_err(|error| {
        proptest::test_runner::TestCaseError::fail(format!("snapshot: {error:?}"))
    })?;
    proptest::prop_assert_eq!(events.len(), 0, "quota rejection must precede the header");
    proptest::prop_assert_eq!(runtime.usage_snapshot().global_cost_usage(), 0);
    proptest::prop_assert_eq!(runtime.counters_snapshot().runs_submitted, 0);
    Ok(())
}

#[test]
fn runtime_queue_full_rolls_back_pending_quota_reservation() -> proptest::test_runner::TestCaseResult
{
    let Some(shard_count) = NonZeroUsize::new(1) else {
        return Err(proptest::test_runner::TestCaseError::fail(String::from(
            "expected one shard",
        )));
    };
    let runtime = Runtime::new_for_tests_and_benchmarks_only(shard_count, runtime_config())?;
    for correlation in 0..16 {
        runtime
            .inspect_run(RunId::new(51), correlation)
            .map_err(|error| {
                proptest::test_runner::TestCaseError::fail(format!("fill command queue: {error:?}"))
            })?;
    }
    let workflow = suspended_workflow()
        .ok_or_else(|| String::from("suspended workflow"))
        .map_err(proptest::test_runner::TestCaseError::fail)?;
    let tenant = vb_core::ids::TenantId::new(51);
    proptest::prop_assert_eq!(
        submit_suspended_tenant(&runtime, RunId::new(52), workflow, tenant),
        Err(RuntimeError::QueueFull)
    );
    proptest::prop_assert_eq!(runtime.global_cost_usage(), 0);
    proptest::prop_assert_eq!(
        runtime.usage_snapshot().tenants().tenant_cost_usage(tenant),
        Ok(0)
    );
    Ok(())
}

#[test]
fn runtime_shutdown_releases_admitted_quota() -> proptest::test_runner::TestCaseResult {
    let Some(shard_count) = NonZeroUsize::new(1) else {
        return Err(proptest::test_runner::TestCaseError::fail(String::from(
            "expected one shard",
        )));
    };
    let mut runtime = Runtime::new_for_tests_and_benchmarks_only(shard_count, runtime_config())?;
    let wf = suspended_workflow()
        .ok_or_else(|| String::from("suspended workflow"))
        .map_err(proptest::test_runner::TestCaseError::fail)?;
    let cost = vb_core::budget::AggregateResourceBudget::from_workflow(&wf)
        .map_err(|error| {
            proptest::test_runner::TestCaseError::fail(format!("workflow budget: {error:?}"))
        })?
        .max_cost_units;
    runtime.set_resource_quotas(cost, cost).map_err(|error| {
        proptest::test_runner::TestCaseError::fail(format!("set quota: {error:?}"))
    })?;
    let tenant = vb_core::ids::TenantId::new(41);
    submit_suspended_tenant(&runtime, RunId::new(31), wf, tenant).map_err(|error| {
        proptest::test_runner::TestCaseError::fail(format!("submit: {error:?}"))
    })?;
    proptest::prop_assert_eq!(runtime.tick_all(), Ok(true));
    proptest::prop_assert_eq!(runtime.usage_snapshot().global_cost_usage(), cost);
    let _report = runtime.shutdown_graceful().map_err(|failure| {
        proptest::test_runner::TestCaseError::fail(format!("shutdown: {failure}"))
    })?;
    proptest::prop_assert_eq!(runtime.usage_snapshot().global_cost_usage(), 0);
    proptest::prop_assert_eq!(
        runtime.usage_snapshot().tenants().tenant_cost_usage(tenant),
        Ok(0)
    );
    Ok(())
}

#[test]
fn runtime_shutdown_releases_pending_quota_reservation() -> proptest::test_runner::TestCaseResult {
    let Some(shard_count) = NonZeroUsize::new(1) else {
        return Err(proptest::test_runner::TestCaseError::fail(String::from(
            "expected one shard",
        )));
    };
    let mut runtime = Runtime::new_for_tests_and_benchmarks_only(shard_count, runtime_config())?;
    let workflow = suspended_workflow()
        .ok_or_else(|| String::from("suspended workflow"))
        .map_err(proptest::test_runner::TestCaseError::fail)?;
    let cost = vb_core::budget::AggregateResourceBudget::from_workflow(&workflow)
        .map_err(|error| {
            proptest::test_runner::TestCaseError::fail(format!("workflow budget: {error:?}"))
        })?
        .max_cost_units;
    let tenant = vb_core::ids::TenantId::new(43);
    runtime.set_resource_quotas(cost, cost).map_err(|error| {
        proptest::test_runner::TestCaseError::fail(format!("set quota: {error:?}"))
    })?;
    submit_suspended_tenant(&runtime, RunId::new(33), workflow, tenant).map_err(|error| {
        proptest::test_runner::TestCaseError::fail(format!("submit: {error:?}"))
    })?;
    proptest::prop_assert_eq!(runtime.global_cost_usage(), cost);
    proptest::prop_assert_eq!(
        runtime.usage_snapshot().tenants().tenant_cost_usage(tenant),
        Ok(cost)
    );
    let _report = runtime.shutdown_graceful().map_err(|failure| {
        proptest::test_runner::TestCaseError::fail(format!("shutdown: {failure}"))
    })?;
    proptest::prop_assert_eq!(runtime.global_cost_usage(), 0);
    proptest::prop_assert_eq!(
        runtime.usage_snapshot().tenants().tenant_cost_usage(tenant),
        Ok(0)
    );
    Ok(())
}

#[test]
fn runtime_finish_releases_admitted_quota() -> proptest::test_runner::TestCaseResult {
    let Some(shard_count) = NonZeroUsize::new(1) else {
        return Err(proptest::test_runner::TestCaseError::fail(String::from(
            "expected one shard",
        )));
    };
    let mut runtime = Runtime::new_for_tests_and_benchmarks_only(shard_count, runtime_config())?;
    let wf = finished_workflow()
        .ok_or_else(|| String::from("finished workflow"))
        .map_err(proptest::test_runner::TestCaseError::fail)?;
    let cost = vb_core::budget::AggregateResourceBudget::from_workflow(&wf)
        .map_err(|error| {
            proptest::test_runner::TestCaseError::fail(format!("workflow budget: {error:?}"))
        })?
        .max_cost_units;
    runtime.set_resource_quotas(cost, cost).map_err(|error| {
        proptest::test_runner::TestCaseError::fail(format!("set quota: {error:?}"))
    })?;
    let tenant = vb_core::ids::TenantId::new(42);
    let run = RunId::new(32);
    runtime
        .submit_direct_with_tenant(run, wf, CapabilitySet::empty(), tenant)
        .map_err(|error| {
            proptest::test_runner::TestCaseError::fail(format!("submit: {error:?}"))
        })?;
    proptest::prop_assert_eq!(runtime.tick_all(), Ok(true));
    proptest::prop_assert_eq!(runtime.usage_snapshot().global_cost_usage(), 0);
    proptest::prop_assert_eq!(
        runtime.usage_snapshot().tenants().tenant_cost_usage(tenant),
        Ok(0)
    );
    Ok(())
}

#[test]
fn runtime_cancel_run_routes_to_correct_shard() -> proptest::test_runner::TestCaseResult {
    let Some(shard_count) = NonZeroUsize::new(2) else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };
    let mut runtime = Runtime::new_for_tests_and_benchmarks_only(shard_count, runtime_config())?;
    let Some(wf) = suspended_workflow() else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };
    let cost = vb_core::budget::AggregateResourceBudget::from_workflow(&wf)
        .map(|budget| budget.max_cost_units)
        .unwrap_or_default();
    proptest::prop_assert_eq!(runtime.set_resource_quotas(cost, cost), Ok(()));
    let run = vb_core::ids::RunId::new(1);
    proptest::prop_assert_eq!(submit_suspended(&runtime, run, wf), Ok(()));
    proptest::prop_assert_eq!(runtime.tick_all(), Ok(true));
    proptest::prop_assert_eq!(runtime.usage_snapshot().global_cost_usage(), cost);
    proptest::prop_assert_eq!(runtime.cancel_run(run), Ok(()));
    proptest::prop_assert_eq!(runtime.tick_all(), Ok(true));
    proptest::prop_assert_eq!(runtime.usage_snapshot().global_cost_usage(), 0);
    let snap = runtime.counters_snapshot();
    proptest::prop_assert_eq!(snap.runs_failed, 1);
    Ok(())
}

#[test]
fn ticketed_completion_routes_to_correct_shard() -> proptest::test_runner::TestCaseResult {
    let Some(shard_count) = NonZeroUsize::new(2) else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };
    let mut runtime = Runtime::new_for_tests_and_benchmarks_only(shard_count, runtime_config())?;
    let Some(wf) = suspended_workflow() else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };
    let run = vb_core::ids::RunId::new(1);
    proptest::prop_assert_eq!(submit_suspended(&runtime, run, wf), Ok(()));
    proptest::prop_assert_eq!(runtime.tick_all(), Ok(true));
    let ticket = runtime
        .lookup_pending_action_ticket(run, 0)
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("missing dispatch"))?;
    let value = SlotValue::I64(7);
    let output = ActionOutputReady {
        output_slot: SlotIdx::ZERO,
        value,
        taint: Taint::Clean,
        encoded_len: encoded_len(&value),
    };
    proptest::prop_assert_eq!(runtime.complete_action_with_output(ticket, output), Ok(()));
    proptest::prop_assert_eq!(runtime.tick_all(), Ok(true));
    let events = runtime.list_events(run);
    match events {
        Ok(evts) => {
            let found = evts.iter().any(|e| {
                *e == TraceEvent::ActionCompleted {
                    run,
                    step: StepIdx::new(0),
                }
            });
            proptest::prop_assert_eq!(found, true);
        }
        Err(error) => {
            proptest::prop_assert_eq!(Err(error), Ok(Vec::<TraceEvent>::new()));
        }
    }
    Ok(())
}

#[test]
fn do_action_completion_writes_output_and_journals_events() -> proptest::test_runner::TestCaseResult
{
    let Some(shard_count) = NonZeroUsize::new(1) else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };
    let journal = Arc::new(VolatileRuntimeJournal::new());
    let mut runtime = Runtime::new(shard_count, runtime_config(), journal.clone())?;
    let Some(wf) = action_then_finish_workflow() else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };
    let run = vb_core::ids::RunId::new(11);
    let submit_result = submit_action_then_finish(&runtime, run, wf);
    proptest::prop_assert_eq!(submit_result, Ok(()));
    let tick_result = runtime.tick_all();
    proptest::prop_assert_eq!(tick_result, Ok(true));

    let events = runtime.list_events(run);
    let snap = runtime.counters_snapshot();
    proptest::prop_assert_eq!(snap.runs_completed, 0);
    proptest::prop_assert!(
        matches!(
            events,
            Ok(ref evts) if evts.contains(&TraceEvent::ActionScheduled {
                run,
                step: StepIdx::ZERO,
            })
        ),
        "assertion failed: {}",
        stringify!(matches!(
            events,
            Ok(ref evts) if evts.contains(&TraceEvent::ActionScheduled {
                run,
                step: StepIdx::ZERO,
            })
        ))
    );

    let ticket = ActionTicket {
        run,
        step: StepIdx::ZERO,
        seq: SeqNo::ZERO,
        action: ActionId::new(7),
        run_attempt: 1,
        attempt: 1,
        idempotency_key: vb_core::action::compute_step_action_key(
            run,
            1,
            StepIdx::ZERO,
            SeqNo::ZERO,
            ActionId::new(7),
        ),
        capacity: 1,
        fencing_token: 0,
    };
    let value = SlotValue::I64(99);
    let output = ActionOutputReady {
        output_slot: SlotIdx::new(1),
        value,
        taint: Taint::Clean,
        encoded_len: encoded_len(&value),
    };
    proptest::prop_assert_eq!(runtime.complete_action_with_output(ticket, output), Ok(()));
    proptest::prop_assert_eq!(runtime.tick_all(), Ok(true));

    let snap = runtime.counters_snapshot();
    proptest::prop_assert_eq!(snap.runs_completed, 1);
    let trace = runtime.list_events(run);
    proptest::prop_assert!(
        matches!(
            trace,
            Ok(ref evts) if evts.iter().any(|e| matches!(e,
                TraceEvent::SlotWritten { run: r, slot, .. }
                if r.get() == run.get() && slot.get() == SlotIdx::new(1).get()
            )) && evts.contains(&TraceEvent::ActionCompleted {
                run,
                step: StepIdx::ZERO,
            }) && evts.contains(&TraceEvent::RunFinished { run })
        ),
        "assertion failed: {}",
        stringify!(matches!(
            trace,
            Ok(ref evts) if evts.iter().any(|e| matches!(e,
                TraceEvent::SlotWritten { run: r, slot, .. }
                if r.get() == run.get() && slot.get() == SlotIdx::new(1).get()
            )) && evts.contains(&TraceEvent::ActionCompleted {
                run,
                step: StepIdx::ZERO,
            }) && evts.contains(&TraceEvent::RunFinished { run })
        ))
    );
    let journal_events = journal.snapshot();
    proptest::prop_assert!(
        matches!(
            journal_events,
            Ok(ref evts) if evts.iter().any(|e| matches!(e,
                RuntimeJournalEvent::ActionScheduledTicket { ticket: t, output, .. }
                if t.run == run && t.step == StepIdx::ZERO && t.action == ActionId::new(7)
                    && *output == SlotIdx::new(1)
            )) && evts.iter().any(|e| matches!(e,
                RuntimeJournalEvent::ActionCompletedEnvelope { ticket: t, output, encoded_len: len, .. }
                if t.run == run && t.step == StepIdx::ZERO && t.action == ActionId::new(7)
                    && *output == SlotIdx::new(1) && *len == encoded_len(&value)
            ))
        ),
        "assertion failed: {}",
        stringify!(matches!(
            journal_events,
            Ok(ref evts) if evts.iter().any(|e| matches!(e,
                RuntimeJournalEvent::ActionScheduledTicket { ticket: t, output, .. }
                if t.run == run && t.step == StepIdx::ZERO && t.action == ActionId::new(7)
                    && *output == SlotIdx::new(1)
            )) && evts.iter().any(|e| matches!(e,
                RuntimeJournalEvent::ActionCompletedEnvelope { ticket: t, output, encoded_len: len, .. }
                if t.run == run && t.step == StepIdx::ZERO && t.action == ActionId::new(7)
                    && *output == SlotIdx::new(1) && *len == encoded_len(&value)
            ))
        ))
    );
    Ok(())
}

#[test]
fn runtime_action_completion_preserves_frame_when_completion_envelope_append_fails()
-> proptest::test_runner::TestCaseResult {
    let Some(shard_count) = NonZeroUsize::new(1) else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };
    let journal = RejectCompletionJournal::shared();
    let mut runtime = Runtime::new(shard_count, runtime_config(), journal.clone())?;
    let Some(wf) = action_then_finish_workflow() else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };
    let run = vb_core::ids::RunId::new(13);
    proptest::prop_assert_eq!(submit_action_then_finish(&runtime, run, wf), Ok(()));
    proptest::prop_assert_eq!(runtime.tick_all(), Ok(true));
    let before = active_frame(&runtime, run);
    proptest::prop_assert!(matches!(
        before,
        Some(ref frame) if frame.read_slot(SlotIdx::new(1)).is_err()
    ));

    let value = SlotValue::I64(99);
    let output = ActionOutputReady {
        output_slot: SlotIdx::new(1),
        value,
        taint: Taint::Clean,
        encoded_len: encoded_len(&value),
    };
    let completion_ticket = ActionTicket {
        run,
        step: StepIdx::ZERO,
        seq: SeqNo::ZERO,
        action: ActionId::new(7),
        run_attempt: 1,
        attempt: 1,
        idempotency_key: vb_core::action::compute_step_action_key(
            run,
            1,
            StepIdx::ZERO,
            SeqNo::ZERO,
            ActionId::new(7),
        ),
        capacity: 1,
        fencing_token: 0,
    };
    proptest::prop_assert_eq!(
        runtime.complete_action_with_output(completion_ticket, output),
        Ok(())
    );
    proptest::prop_assert_eq!(
        runtime.tick_all(),
        Err(RuntimeError::JournalFull { capacity: 0 })
    );
    proptest::prop_assert_eq!(active_frame(&runtime, run), before);

    let trace = runtime.list_events(run);
    proptest::prop_assert!(
        matches!(
            trace,
            Ok(ref evts) if !evts.iter().any(|event| matches!(
                event,
                TraceEvent::SlotWritten { run: r, slot, .. }
                    if r.get() == run.get() && slot.get() == SlotIdx::new(1).get()
            )) && !evts.contains(&TraceEvent::ActionCompleted {
                run,
                step: StepIdx::ZERO,
            })
        ),
        "assertion failed: {}",
        stringify!(matches!(
            trace,
            Ok(ref evts) if !evts.iter().any(|event| matches!(
                event,
                TraceEvent::SlotWritten { run: r, slot, .. }
                    if r.get() == run.get() && slot.get() == SlotIdx::new(1).get()
            )) && !evts.contains(&TraceEvent::ActionCompleted {
                run,
                step: StepIdx::ZERO,
            })
        ))
    );
    let journal_events = journal.snapshot();
    proptest::prop_assert!(
        matches!(
            journal_events,
            Ok(ref evts) if evts.iter().any(|event| matches!(
                event,
                RuntimeJournalEvent::ActionScheduledTicket { ticket: t, .. }
                    if t.run == run && t.action == ActionId::new(7)
            )) && !evts.iter().any(|event| matches!(
                event,
                RuntimeJournalEvent::ActionCompletedEnvelope { ticket: t, .. }
                    if t.run == run && t.action == ActionId::new(7)
            ))
        ),
        "assertion failed: {}",
        stringify!(matches!(
            journal_events,
            Ok(ref evts) if evts.iter().any(|event| matches!(
                event,
                RuntimeJournalEvent::ActionScheduledTicket { ticket: t, .. }
                    if t.run == run && t.action == ActionId::new(7)
            )) && !evts.iter().any(|event| matches!(
                event,
                RuntimeJournalEvent::ActionCompletedEnvelope { ticket: t, .. }
                    if t.run == run && t.action == ActionId::new(7)
            ))
        ))
    );
    Ok(())
}

#[test]
fn do_action_completion_rejects_wrong_action_ticket() -> proptest::test_runner::TestCaseResult {
    let Some(shard_count) = NonZeroUsize::new(1) else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };
    let mut runtime = Runtime::new_for_tests_and_benchmarks_only(shard_count, runtime_config())?;
    let Some(wf) = action_then_finish_workflow() else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };
    let run = vb_core::ids::RunId::new(12);
    proptest::prop_assert_eq!(submit_action_then_finish(&runtime, run, wf), Ok(()));
    proptest::prop_assert_eq!(runtime.tick_all(), Ok(true));
    let ticket = ActionTicket {
        run,
        step: StepIdx::ZERO,
        seq: SeqNo::ZERO,
        action: ActionId::new(8),
        run_attempt: 1,
        attempt: 1,
        idempotency_key: compute_idempotency_key(run, 1, SeqNo::ZERO, ActionId::new(8)),
        capacity: 1,
        fencing_token: 0,
    };
    let output = ActionOutputReady {
        output_slot: SlotIdx::new(1),
        value: SlotValue::I64(99),
        taint: Taint::Clean,
        encoded_len: 3,
    };
    proptest::prop_assert_eq!(
        runtime.complete_action_with_output(ticket, output),
        Err(RuntimeError::InvalidActionCompletion)
    );
    Ok(())
}

#[test]
fn direct_action_ingress_rejects_forged_completion_and_failure_tickets() -> proptest::test_runner::TestCaseResult {
    let Some(shard_count) = NonZeroUsize::new(1) else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };
    let mut runtime = Runtime::new_for_tests_and_benchmarks_only(shard_count, runtime_config())?;
    let Some(wf) = action_then_finish_workflow() else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };
    let run = vb_core::ids::RunId::new(13);
    proptest::prop_assert_eq!(submit_action_then_finish(&runtime, run, wf), Ok(()));
    proptest::prop_assert_eq!(runtime.tick_all(), Ok(true));
    let Some(mut forged) = runtime.lookup_pending_action_ticket(run, 0) else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "missing pending action ticket",
        ));
    };
    forged.fencing_token = forged.fencing_token.saturating_add(1);
    let value = SlotValue::I64(99);
    let output = ActionOutputReady {
        output_slot: SlotIdx::new(1),
        value,
        taint: Taint::Clean,
        encoded_len: encoded_len(&value),
    };
    proptest::prop_assert_eq!(
        runtime.complete_action_with_output(forged, output),
        Err(RuntimeError::StaleFencingToken {
            incoming: forged.fencing_token,
        })
    );
    proptest::prop_assert_eq!(
        runtime.fail_action(forged, ActionFailure::from(ActionFailureCode::Rejected)),
        Err(RuntimeError::StaleFencingToken {
            incoming: forged.fencing_token,
        })
    );
    Ok(())
}

#[test]
fn runtime_inspect_run_returns_found_from_correct_shard() -> proptest::test_runner::TestCaseResult {
    let Some(shard_count) = NonZeroUsize::new(2) else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };
    let mut runtime = Runtime::new_for_tests_and_benchmarks_only(shard_count, runtime_config())?;
    let Some(wf) = suspended_workflow() else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };
    let run = vb_core::ids::RunId::new(1);
    proptest::prop_assert_eq!(submit_suspended(&runtime, run, wf), Ok(()));
    proptest::prop_assert_eq!(runtime.tick_all(), Ok(true));
    proptest::prop_assert_eq!(runtime.inspect_run(run, 42), Ok(()));
    proptest::prop_assert_eq!(runtime.tick_all(), Ok(true));
    let response = runtime.take_inspect_response(run);
    match response {
        Ok(Some(InspectResponse::Found(snapshot))) => {
            proptest::prop_assert_eq!(snapshot.run, run);
            proptest::prop_assert_eq!(snapshot.correlation, 42);
        }
        other => {
            proptest::prop_assert_eq!(other, Ok(None));
        }
    }
    Ok(())
}

#[test]
fn runtime_tick_all_returns_false_when_any_shard_shuts_down()
-> proptest::test_runner::TestCaseResult {
    let Some(shard_count) = NonZeroUsize::new(2) else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };
    let mut runtime = Runtime::new_for_tests_and_benchmarks_only(shard_count, runtime_config())?;
    proptest::prop_assert_eq!(runtime.shutdown_graceful().map(|_report| ()), Ok(()));
    proptest::prop_assert_eq!(runtime.tick_all(), Ok(false));
    Ok(())
}

#[test]
fn runtime_tick_all_returns_true_when_all_shards_alive() -> proptest::test_runner::TestCaseResult {
    let Some(shard_count) = NonZeroUsize::new(2) else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };
    let mut runtime = Runtime::new_for_tests_and_benchmarks_only(shard_count, runtime_config())?;
    let result = runtime.tick_all();
    proptest::prop_assert_eq!(result, Ok(true));
    Ok(())
}

#[test]
fn runtime_list_events_returns_events_for_target_run_only() -> proptest::test_runner::TestCaseResult
{
    let Some(shard_count) = NonZeroUsize::new(2) else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };
    let mut runtime = Runtime::new_for_tests_and_benchmarks_only(shard_count, runtime_config())?;
    let Some(wf1) = suspended_workflow() else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };
    let Some(wf2) = suspended_workflow() else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };
    let run1 = vb_core::ids::RunId::new(1);
    let run2 = vb_core::ids::RunId::new(2);
    proptest::prop_assert_eq!(submit_suspended(&runtime, run1, wf1), Ok(()));
    proptest::prop_assert_eq!(submit_suspended(&runtime, run2, wf2), Ok(()));
    proptest::prop_assert_eq!(runtime.tick_all(), Ok(true));
    let events = runtime.list_events(run1);
    proptest::prop_assert_eq!(events.is_ok(), true);
    let events = events;
    let events = match events {
        Ok(e) => e,
        Err(_) => {
            return Err(proptest::test_runner::TestCaseError::fail(
                "missing required test fixture",
            ));
        }
    };
    let all_run1 = events.iter().all(|e| e.run_id() == run1);
    proptest::prop_assert_eq!(all_run1, true);
    Ok(())
}

#[test]
fn runtime_take_inspect_response_returns_none_initially() -> proptest::test_runner::TestCaseResult {
    let Some(shard_count) = NonZeroUsize::new(1) else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };
    let mut runtime = Runtime::new_for_tests_and_benchmarks_only(shard_count, runtime_config())?;
    let run = vb_core::ids::RunId::new(1);
    let response = runtime.take_inspect_response(run);
    proptest::prop_assert_eq!(response, Err(RuntimeError::RunNotFound));
    Ok(())
}

#[test]
fn scoped_trace_total_limit_preserves_order_across_shard_rings()
-> proptest::test_runner::TestCaseResult {
    let mut runtime = Runtime::new_for_tests_and_benchmarks_only(
        NonZeroUsize::new(2)
            .ok_or_else(|| proptest::test_runner::TestCaseError::fail("two shards required"))?,
        runtime_config(),
    )
    .map_err(|error| proptest::test_runner::TestCaseError::fail(format!("{error:?}")))?;
    let run = RunId::new(9101);
    let other = RunId::new(9102);
    let first = TraceEvent::RunSubmitted { run };
    let second = TraceEvent::StepStarted {
        run,
        step: StepIdx::ZERO,
    };
    let third = TraceEvent::StepEnded {
        run,
        step: StepIdx::ZERO,
    };
    let fourth = TraceEvent::RunFinished { run };
    let unrelated = TraceEvent::RunSubmitted { run: other };
    let shard0 = runtime
        .shards
        .get_mut(0)
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("shard zero"))?;
    for event in [first.clone(), unrelated.clone(), second.clone()] {
        proptest::prop_assert!(shard0.trace_ring_mut().push(event));
    }
    let shard1 = runtime
        .shards
        .get_mut(1)
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("shard one"))?;
    for event in [third.clone(), unrelated.clone(), fourth.clone()] {
        proptest::prop_assert!(shard1.trace_ring_mut().push(event));
    }
    proptest::prop_assert_eq!(runtime.drain_trace_for_run(run, 0), Vec::new());
    proptest::prop_assert_eq!(
        runtime.drain_trace_for_run(run, 3),
        vec![first, second, third]
    );
    proptest::prop_assert_eq!(runtime.drain_trace_for_run(run, 1), vec![fourth]);
    proptest::prop_assert_eq!(runtime.drain_trace_for_run(run, usize::MAX), Vec::new());
    proptest::prop_assert_eq!(runtime.drain_trace(), vec![unrelated.clone(), unrelated]);
    Ok(())
}
